//! A press of what a plugin has added (T11, T17): it waits behind what was typed before, and all that the plugin does because of
//! it is one step in its place. Here the test is the plugin.
use authority::{
    Add, Answers, Cause, Cursor, Delete, DeletePage, Expects, Given, Letters, MayChange, Message, Move, News, OfCore,
    PageId, Place, Press, Reason, RemovePicture, RenamePage, Seen, Sender, Spot, Type, UndoWhich, What, Who, Wish,
};
use rules::Run;
use sim_world::{Limits, Settings, Sim, every};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);

struct Plugin {
    me: Sender,
    number: u64,
    may_change: MayChange,
}

impl Plugin {
    fn of(tine: &mut Tine) -> Self {
        Plugin { me: tine.authority.connect_command().sender, number: 0, may_change: MayChange::Everything }
    }
    fn wish(&self, tine: &Tine, because_of: Option<Cause>, what: What) -> Wish {
        let given = Given {
            time: world::time(&tine.env).moment,
            stamps: Run::none_of(rules::TYPED_NOW),
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let (from, expects) = (Who::Plugin("dates".into()), Expects::Nothing);
        Wish { what, given, from, because_of, expects, may_change: self.may_change }
    }
    fn wishes(&mut self, tine: &mut Tine, because_of: Option<Cause>, what: What) -> u64 {
        let wish = self.wish(tine, because_of, what);
        self.number += 1;
        tine.takes(Message::Submit { sender: self.me, number: self.number, wish });
        self.number
    }
    fn answer(&self, tine: &Tine, number: u64) -> Option<Result<(), Reason>> {
        let mine = Answers::Wish { sender: self.me, number };
        tine.heard.iter().filter(|(to, _)| *to == self.me).find_map(|(_, news)| match news {
            News::Accepted(a) if a.answers == mine => Some(Ok(())),
            News::Refused(r) if r.answers == mine => Some(Err(r.reason.clone())),
            _ => None,
        })
    }
    /// It does this, and hears what became of it.
    fn does(&mut self, tine: &mut Tine, because_of: Option<Cause>, what: What) -> Result<(), Reason> {
        let number = self.wishes(tine, because_of, what);
        tine.until(|t| self.answer(t, number).is_some());
        self.answer(tine, number).unwrap()
    }
    fn is_over(&self, tine: &mut Tine, cause: Cause) {
        tine.takes(Message::IsOver(cause));
    }
    /// A block with this word comes at the end of page `b`.
    fn adds(&mut self, tine: &mut Tine, because_of: Cause, word: &str) -> Result<(), Reason> {
        let what = adds(tine, "b", word);
        self.does(tine, Some(because_of), what)
    }
    fn pressed(&self, tine: &Tine) -> Vec<Cause> {
        let mine = tine.heard.iter().filter(|(to, _)| *to == self.me);
        mine.filter_map(|(_, n)| if let News::Pressed { cause, .. } = n { Some(*cause) } else { None }).collect()
    }
    /// The presses that were called off, as it hears of them.
    fn called_off(&self, tine: &Tine) -> Vec<Cause> {
        let mine = tine.heard.iter().filter(|(to, _)| *to == self.me);
        let refused = mine.filter_map(|(_, n)| match n {
            News::Refused(refused) if refused.reason == Reason::CalledOff => Some(refused.answers),
            _ => None,
        });
        let of_other = |answers| match answers {
            Answers::Wish { sender, number } if sender != self.me => Some(Cause { sender, number }),
            _ => None,
        };
        refused.filter_map(of_other).collect()
    }
}

fn adds(tine: &Tine, name: &str, word: &str) -> What {
    What::Add(Add { page: page(tine, name).id, place: None, text: format!("- {word}"), author: None, sent: None })
}
/// At the end of the block with this number.
fn types_in(tine: &Tine, name: &str, block: usize, text: &str) -> What {
    let page = page(tine, name);
    let block = page.blocks().nth(block).unwrap();
    let spot = Spot { page: page.id, block: block.id, behind: block.behind(block.text().len()) };
    What::Type(Type { spot, text: text.into(), instead_of: None })
}
fn redo() -> What {
    What::OfCore(OfCore::Redo(UndoWhich::default()))
}
/// With the cursor behind the last letter of page `a`.
fn presses(tine: &mut Tine, row: &mut Row, plugin: &Plugin) -> Cause {
    let What::Type(Type { spot, .. }) = types(tine, "a", "") else { unreachable!() };
    let mut wish = row.wish(
        tine,
        What::OfCore(OfCore::Press(Press {
            plugin: plugin.me,
            command: "done".into(),
            page: Some(spot.page),
            block: Some(spot.block),
        })),
    );
    wish.given.cursor = Cursor::At(spot);
    row.number += 1;
    tine.takes(Message::Submit { sender: row.me, number: row.number, wish });
    Cause { sender: row.me, number: row.number }
}
#[track_caller]
fn does(tine: &mut Tine, row: &mut Row, what: What) -> String {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish).pop().unwrap()
}
fn writes(tine: &mut Tine, row: &mut Row, word: &str) {
    let what = types(tine, "a", word);
    assert_eq!(does(tine, row, what), "done");
}
fn cursor_after(tine: &Tine, row: &Row, number: u64) -> Cursor {
    let mine = Answers::Wish { sender: row.me, number };
    let its = |(_, news): &(Sender, News)| match news {
        News::Accepted(a) if a.answers == mine => Some(a.cursor.clone()),
        _ => None,
    };
    tine.heard.iter().find_map(its).unwrap()
}

/// He presses, types on, and the plugin answers late and twice: the first Ctrl+Z takes back what he has typed since, the next all
/// that the plugin did, and the cursor stands where it stood at the press. Redo the same way back.
#[test]
fn a_late_answer_is_one_step_in_the_place_of_the_press() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        writes(tine, &mut row, " before");
        let cause = presses(tine, &mut row, &plugin);
        assert_eq!(row.answers(tine, cause.number), ["waits: Plugin"]);
        assert_eq!(plugin.pressed(tine), [cause]);
        let What::Type(Type { spot: stood, .. }) = types(tine, "a", "") else { unreachable!() };
        writes(tine, &mut row, " behind");
        passes(tine, 60 * SECOND); // however long it takes
        plugin.adds(tine, cause, "first").unwrap();
        row.until_done(tine, cause.number);
        assert_eq!(row.answers(tine, cause.number), ["waits: Plugin", "done"]);
        writes(tine, &mut row, " more");
        plugin.adds(tine, cause, "second").unwrap();
        assert_eq!(text(tine, "a"), "- one\n- two before behind more\n");
        assert_eq!(text(tine, "b"), "- three\n- first\n- second\n");

        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "a"), "- one\n- two before behind\n");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "a"), "- one\n- two before\n");
        assert_eq!(text(tine, "b"), "- three\n- first\n- second\n");
        let third = row.wishes(tine, undo());
        row.until_done(tine, third);
        assert_eq!(text(tine, "b"), "- three\n");
        assert_eq!(cursor_after(tine, &row, third), Cursor::At(stood));
        assert_eq!(text(tine, "a"), "- one\n- two before\n");
        assert_eq!(plugin.adds(tine, cause, "third"), Err(Reason::TakenBack));

        for _ in 0..3 {
            assert_eq!(does(tine, &mut row, redo()), "done");
        }
        assert_eq!(text(tine, "a"), "- one\n- two before behind more\n");
        assert_eq!(text(tine, "b"), "- three\n- first\n- second\n");
        plugin.adds(tine, cause, "third").unwrap();
        for _ in 0..3 {
            assert_eq!(does(tine, &mut row, undo()), "done");
        }
        assert_eq!(text(tine, "b"), "- three\n");
        closes(tine);
    });
}

/// The plugin writes in the very block in which he goes on typing.
#[test]
fn both_in_one_block() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let cause = presses(tine, &mut row, &plugin);
        let marks = types_in(tine, "a", 1, " (done)");
        writes(tine, &mut row, " behind");
        plugin.does(tine, Some(cause), marks).unwrap();
        let both = text(tine, "a");
        assert!(both.contains("(done)") && both.contains("behind"), "{both}");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "a"), "- one\n- two (done)\n");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        closes(tine);
    });
}

/// Undo before the first change calls the press off and takes nothing else; what comes later because of it is refused, also when
/// nothing could be redone any more. The same if he says so by its number.
#[test]
fn an_undo_before_the_first_change() {
    for by_number in [false, true] {
        lives(move |tine| {
            let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
            writes(tine, &mut row, " before");
            let cause = presses(tine, &mut row, &plugin);
            if by_number {
                tine.takes(Message::CallOff(Answers::Wish { sender: cause.sender, number: cause.number }));
            } else {
                assert_eq!(does(tine, &mut row, undo()), "done");
            }
            assert_eq!(row.answers(tine, cause.number), ["waits: Plugin", "CalledOff"]);
            assert_eq!(plugin.called_off(tine), [cause]);
            assert_eq!(text(tine, "a"), "- one\n- two before\n");
            writes(tine, &mut row, " behind");
            assert_eq!(plugin.adds(tine, cause, "late"), Err(Reason::TakenBack));
            assert_eq!(text(tine, "b"), "- three\n");
            closes(tine);
        });
    }
}

/// The plugin is through and has changed nothing, as if it had only opened a page: the press is no step, nobody is told of a
/// refusal, and nothing comes of it later. After a change it makes no difference.
#[test]
fn a_press_of_which_nothing_came() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        writes(tine, &mut row, " before");
        let cause = presses(tine, &mut row, &plugin);
        plugin.is_over(tine, cause);
        assert_eq!(row.answers(tine, cause.number), ["waits: Plugin", "done"]);
        assert_eq!(plugin.adds(tine, cause, "late"), Err(Reason::TakenBack));
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "a"), "- one\n- two\n");

        let cause = presses(tine, &mut row, &plugin);
        plugin.adds(tine, cause, "first").unwrap();
        plugin.is_over(tine, cause);
        plugin.adds(tine, cause, "second").unwrap();
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        closes(tine);
    });
}

/// Between two answers somebody else moves what the first one moved: Undo doesn't override him, as without the second answer.
#[test]
fn what_others_changed_between_two_answers_is_in_the_way() {
    for answers_again in [false, true] {
        lives(move |tine| {
            let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
            let cause = presses(tine, &mut row, &plugin);
            let (a, b) = (page(tine, "a"), page(tine, "b"));
            let (one, three) = (a.blocks().next().unwrap().id, b.blocks().next().unwrap().id);
            let to = |under, after| Place { page: b.id, under, after };
            plugin
                .does(tine, Some(cause), What::Move(Move { page: a.id, blocks: vec![one], to: to(None, Some(three)) }))
                .unwrap();
            let agent = tine.asks(What::Move(Move { page: b.id, blocks: vec![one], to: to(Some(three), None) }));
            tine.until(|t| t.heard.iter().any(|(who, n)| *who == agent && matches!(n, News::Accepted(_))));
            if answers_again {
                plugin.adds(tine, cause, "second").unwrap();
            }
            let before = text(tine, "b");
            assert_eq!(does(tine, &mut row, undo()), "ChangedByOthers", "{answers_again}");
            assert_eq!(text(tine, "b"), before);
            closes(tine);
        });
    }
}

/// His step was taken back and something else typed, so it can't be done again; and a step that others have changed is dropped by
/// Undo: nothing more comes in either case.
#[test]
fn nothing_comes_after_it_was_taken_back() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let cause = presses(tine, &mut row, &plugin);
        plugin.adds(tine, cause, "first").unwrap();
        assert_eq!(does(tine, &mut row, undo()), "done");
        writes(tine, &mut row, " else");
        assert_eq!(plugin.adds(tine, cause, "second"), Err(Reason::TakenBack));
        assert_eq!(text(tine, "b"), "- three\n");

        let cause = presses(tine, &mut row, &plugin);
        plugin.adds(tine, cause, "first").unwrap();
        let into = types_in(tine, "b", 1, "ly");
        let agent = tine.asks(into);
        tine.until(|t| t.heard.iter().any(|(to, n)| *to == agent && matches!(n, News::Accepted(_))));
        let answer = does(tine, &mut row, undo());
        let after = text(tine, "b");
        assert_eq!(plugin.adds(tine, cause, "second"), Err(Reason::TakenBack), "after {answer}");
        assert_eq!(text(tine, "b"), after);
        closes(tine);
    });
}

/// A later answer joins and leaves alone what can be redone; the first one is an act of his, at the place of the press.
#[test]
fn what_can_be_redone_stays_when_a_later_answer_comes() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let cause = presses(tine, &mut row, &plugin);
        writes(tine, &mut row, " since");
        assert_eq!(does(tine, &mut row, undo()), "done");
        plugin.adds(tine, cause, "first").unwrap();
        plugin.adds(tine, cause, "second").unwrap();
        assert_eq!(does(tine, &mut row, redo()), "done");
        assert_eq!(text(tine, "a"), "- one\n- two since\n");

        assert_eq!(does(tine, &mut row, undo()), "done");
        let cause = presses(tine, &mut row, &plugin);
        plugin.adds(tine, cause, "third").unwrap();
        assert_eq!(does(tine, &mut row, redo()), "NothingToRedo");
        closes(tine);
    });
}

/// Two presses wait at once, and the later one is answered first: Undo goes by the order of the presses.
#[test]
fn two_presses() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let (one, two) = (presses(tine, &mut row, &plugin), presses(tine, &mut row, &plugin));
        plugin.adds(tine, two, "two").unwrap();
        plugin.adds(tine, one, "one").unwrap();
        plugin.adds(tine, two, "two again").unwrap();
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n- one\n");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        assert_eq!(does(tine, &mut row, undo()), "NothingToUndo");
        closes(tine);
    });
}

/// A change that changes nothing makes no step: the press waits on and can still be called off.
#[test]
fn a_change_that_changes_nothing_leaves_the_press_waiting() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let cause = presses(tine, &mut row, &plugin);
        let nothing = types_in(tine, "a", 0, "");
        plugin.does(tine, Some(cause), nothing).unwrap();
        assert_eq!(row.answers(tine, cause.number), ["waits: Plugin"]);
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(row.answers(tine, cause.number).last().unwrap(), "CalledOff");
        closes(tine);
    });
}

/// What he typed in another window before the plugin answered is there first, and Undo in either window goes by the order in which
/// he did things.
#[test]
fn two_windows() {
    lives(|tine| {
        let (mut mine, mut other, mut plugin) = (Row::of(tine), Row::of(tine), Plugin::of(tine));
        let cause = presses(tine, &mut mine, &plugin);
        tine.takes(Message::Given { sender: other.me });
        let what = adds(tine, "b", "late");
        let change = plugin.wishes(tine, Some(cause), what);
        let request = other.request(tine);
        passes(tine, 5 * SECOND);
        assert_eq!(plugin.answer(tine, change), None); // the window owes its last letters
        let typed = types(tine, "b", " typed");
        let typed = other.wishes(tine, typed);
        tine.takes(Message::LastNumber { sender: other.me, request, number: typed });
        tine.until(|t| plugin.answer(t, change).is_some());
        assert_eq!(text(tine, "b"), "- three typed\n- late\n");
        assert_eq!(does(tine, &mut mine, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n- late\n");
        assert_eq!(does(tine, &mut other, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");

        // Undo in the other window also calls off; and the window of the press may have gone
        let cause = presses(tine, &mut mine, &plugin);
        assert_eq!(does(tine, &mut other, undo()), "done");
        assert_eq!(plugin.called_off(tine), [cause]);
        let cause = presses(tine, &mut mine, &plugin);
        tine.takes(Message::Gone { sender: mine.me });
        plugin.adds(tine, cause, "alone").unwrap();
        assert_eq!(does(tine, &mut other, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        closes(tine);
    });
}

/// "This page only": a press belongs to the page on which it was made.
#[test]
fn undo_held_to_a_page() {
    lives(|tine| {
        let (mut row, plugin) = (Row::of(tine), Plugin::of(tine));
        let typed = types(tine, "b", " word");
        assert_eq!(does(tine, &mut row, typed), "done");
        let cause = presses(tine, &mut row, &plugin);
        let on = |page: PageId| What::OfCore(OfCore::Undo(UndoWhich { page: Some(page), step: None }));
        let (a, b) = (page(tine, "a").id, page(tine, "b").id);
        assert_eq!(does(tine, &mut row, on(b)), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        assert_eq!(row.answers(tine, cause.number), ["waits: Plugin"]);
        assert_eq!(does(tine, &mut row, on(a)), "done");
        assert_eq!(row.answers(tine, cause.number).last().unwrap(), "CalledOff");
        closes(tine);
    });
}

/// It never answers: he works on as long as he likes, and Tine ends without it.
#[test]
fn a_plugin_that_never_answers() {
    lives(|tine| {
        let (mut row, plugin) = (Row::of(tine), Plugin::of(tine));
        let cause = presses(tine, &mut row, &plugin);
        writes(tine, &mut row, " on");
        passes(tine, 600 * SECOND);
        assert_eq!(tine.env.text("/graph/pages/a.md").unwrap(), "- one\n- two on\n");
        closes(tine);
        assert_eq!(row.answers(tine, cause.number).last().unwrap(), "CalledOff");
    });
}

/// Killed anywhere while a press waits: what he typed behind it is whole or not there, nothing of the plugin is, and nobody knows
/// the press any more.
#[test]
fn tine_is_killed_while_a_press_waits() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n- two\n");
        env.put("/graph/pages/b.md", "- three\n");
        let pressed = Rc::new(Cell::new(None));
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| t.page().is_some());
            if let Some(Cause { sender, number }) = pressed.get() {
                let mut again = Row::of(&mut tine);
                let wish = again.wish(&tine, undo());
                tine.takes(Message::Submit { sender, number, wish });
                let old = Row { me: sender, ..again };
                assert_eq!(old.answers(&tine, number), ["NotKnown"]);
            } else {
                let (mut row, plugin) = (Row::of(&mut tine), Plugin::of(&mut tine));
                pressed.set(Some(presses(&mut tine, &mut row, &plugin)));
                writes(&mut tine, &mut row, " behind");
                passes(&mut tine, 5 * SECOND);
            }
            closes(&mut tine);
        });
        sim.limits = Limits { kills: 1, power_losses: 1, steps: 20_000, in_turn: true, ..sim.limits };
        sim.run()?;
        let (a, b) = (env.text("/graph/pages/a.md").unwrap(), env.text("/graph/pages/b.md").unwrap());
        let is_right = ["- one\n- two\n", "- one\n- two behind\n"].contains(&&*a) && b == "- three\n";
        if is_right { Ok(()) } else { Err(format!("{a:?} {b:?}")) }
    };
    let searched = every(&run, 1, 3000);
    println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

/// Switched off in the middle: what it did stays one step, what waits for it is called off at once, and so is what it has wished
/// for and wasn't done yet. A press after that waits for nobody.
#[test]
fn a_plugin_that_is_switched_off() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let other = Row::of(tine);
        let begun = presses(tine, &mut row, &plugin);
        plugin.adds(tine, begun, "first").unwrap();
        let waits = [presses(tine, &mut row, &plugin), presses(tine, &mut row, &plugin)];
        tine.takes(Message::Given { sender: other.me }); // so its next change waits for that window
        let what = adds(tine, "b", "second");
        plugin.wishes(tine, Some(begun), what);
        let request = other.request(tine);
        tine.takes(Message::Gone { sender: plugin.me });
        for cause in waits {
            assert_eq!(row.answers(tine, cause.number).last().unwrap(), "CalledOff");
        }
        tine.takes(Message::LastNumber { sender: other.me, request, number: 0 });
        passes(tine, SECOND);
        assert_eq!(text(tine, "b"), "- three\n- first\n");
        let late = presses(tine, &mut row, &plugin);
        assert_eq!(row.answers(tine, late.number), ["CalledOff"]);
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        closes(tine);
    });
}

/// An act over several files is one of its changes like any other, and waits for its files meanwhile.
#[test]
fn a_change_over_several_files() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let link = types(tine, "b", " [[a]]");
        assert_eq!(does(tine, &mut row, link), "done");
        let cause = presses(tine, &mut row, &plugin);
        writes(tine, &mut row, " since");
        let (page, into) = (page(tine, "a").id, vec![]);
        let named = RenamePage { page, name: "c".into(), is_sure: true, into, takes_alias: false, had: None };
        plugin.does(tine, Some(cause), What::RenamePage(named)).unwrap();
        plugin.adds(tine, cause, "renamed").unwrap();
        assert_eq!(text(tine, "b"), "- three [[c]]\n- renamed\n");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "c"), "- one\n- two\n");
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three [[a]]\n");
        assert_eq!(text(tine, "a"), "- one\n- two\n");
        closes(tine);
    });
}

/// Nobody knows the press (it is further back than steps are kept): what comes then is a step older than all others, and one.
#[test]
fn a_press_that_was_forgotten() {
    lives(|tine| {
        let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
        let forgotten = Cause { sender: row.me, number: 1000 };
        plugin.adds(tine, forgotten, "alone").unwrap();
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(text(tine, "b"), "- three\n");
        writes(tine, &mut row, " oldest");
        let newest = types(tine, "b", " newest");
        assert_eq!(does(tine, &mut row, newest), "done");
        let forgotten = Cause { number: 1001, ..forgotten };
        plugin.adds(tine, forgotten, "late").unwrap();
        plugin.adds(tine, forgotten, "later").unwrap();
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(
            (text(tine, "a").as_str(), text(tine, "b").as_str()),
            ("- one\n- two oldest\n", "- three\n- late\n- later\n")
        );
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!(
            (text(tine, "a").as_str(), text(tine, "b").as_str()),
            ("- one\n- two\n", "- three\n- late\n- later\n")
        );
        assert_eq!(does(tine, &mut row, undo()), "done");
        assert_eq!((text(tine, "a").as_str(), text(tine, "b").as_str()), ("- one\n- two\n", "- three\n"));
        closes(tine);
    });
}

/// The picture went with a change that joined the step: it comes back with it, and goes with it again.
#[test]
fn a_picture_that_a_plugin_removed() {
    lives_with(
        &[("pages/a.md", "- one\n"), ("pages/b.md", "- three\n- ![](../assets/x.png)\n")],
        |_| {},
        |tine| {
            tine.env.put("/graph/assets/x.png", "a picture");
            let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
            let cause = presses(tine, &mut row, &plugin);
            let b = page(tine, "b");
            let block = b.blocks().last().unwrap();
            let letters = Letters { page: b.id, block: block.id, runs: block.letters(0..block.text().len()) };
            let removes = What::RemovePicture(RemovePicture { letters, file: "assets/x.png".into() });
            plugin.adds(tine, cause, "first").unwrap();
            plugin.does(tine, Some(cause), removes).unwrap();
            passes(tine, Duration::from_secs(5));
            assert_eq!(tine.env.text("/graph/assets/x.png"), None);
            assert_eq!(does(tine, &mut row, undo()), "done");
            passes(tine, Duration::from_secs(5));
            assert_eq!(tine.env.text("/graph/assets/x.png").as_deref(), Some("a picture"));
            assert_eq!(does(tine, &mut row, redo()), "done");
            passes(tine, Duration::from_secs(5));
            assert_eq!(tine.env.text("/graph/assets/x.png"), None);
            closes(tine);
        },
    );
}

/// Held to what it may change, by what came of the wish and not by its name.
#[test]
fn a_wish_within_its_limits() {
    let files = [("pages/a.md", "- one\n\t- under\n- two\n"), ("pages/b.md", "- three [[a]]\n")];
    lives_with(
        &files,
        |_| {},
        |tine| {
            let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
            let a = page(tine, "a");
            let (one, under) = (a.blocks().next().unwrap().clone(), a.blocks().nth(1).unwrap().clone());
            let seen =
                |block: &rules::Block| Seen { block: block.id, print: page::print_of(block, page::Kind::Markdown) };
            let all = |tine: &Tine| (text(tine, "a"), text(tine, "b"));
            let before = all(tine);
            let in_one = types_in(tine, "a", 0, " more");
            let in_under = types_in(tine, "a", 1, " more");
            let in_b = types_in(tine, "b", 0, " more");
            let goes = What::Delete(Delete { page: a.id, blocks: vec![seen(&under)], unseen: false });
            let rename =
                RenamePage { page: a.id, name: "c".into(), is_sure: true, into: vec![], takes_alias: false, had: None };
            let renames = What::RenamePage(rename); // the link on the other page would follow
            let print = page::print_of_page(&a);
            let deletes = What::DeletePage(DeletePage { page: a.id, print, called: None });
            let cases = [
                (MayChange::Nothing, vec![], vec![&in_one, &in_b, &renames]),
                (
                    MayChange::Block { page: a.id, block: one.id },
                    vec![&in_one],
                    vec![&in_under, &in_b, &goes, &renames],
                ),
                (MayChange::Page(a.id), vec![&in_one, &in_under, &goes], vec![&in_b, &renames, &deletes]),
                (MayChange::Everything, vec![&in_one, &in_b, &goes, &renames], vec![]),
            ];
            for (may_change, allowed, refused) in cases {
                plugin.may_change = may_change;
                let cause = presses(tine, &mut row, &plugin);
                for what in refused {
                    let answer = plugin.does(tine, Some(cause), what.clone());
                    assert_eq!(answer, Err(Reason::NotAllowed), "{may_change:?}: {what:?}");
                    assert_eq!(all(tine), before);
                }
                assert_eq!(row.answers(tine, cause.number), ["waits: Plugin"]);
                for what in allowed {
                    assert_eq!(plugin.does(tine, Some(cause), what.clone()), Ok(()), "{may_change:?}: {what:?}");
                }
                assert_eq!(does(tine, &mut row, undo()), "done");
                assert_eq!(all(tine), before, "{may_change:?}");
            }
            // a page that has no file yet gets one with its first words
            let b = page(tine, "b");
            let print = page::print_of_page(&b);
            let deletes = What::DeletePage(DeletePage { page: b.id, print, called: None });
            assert_eq!(does(tine, &mut row, deletes), "done");
            plugin.may_change = MayChange::Page(b.id);
            let cause = presses(tine, &mut row, &plugin);
            let first = What::Add(Add { page: b.id, place: None, text: "- new".into(), author: None, sent: None });
            assert_eq!(plugin.does(tine, Some(cause), first), Ok(()));
            // what only the core does is for the user
            assert_eq!(plugin.does(tine, None, undo()), Err(Reason::NotAllowed));
            closes(tine);
        },
    );
}

/// "The block you run it on": it may answer below, and go on with its answer, but what stood there stays as it is.
#[test]
fn a_plugin_answers_under_the_block() {
    lives_with(
        &[("pages/a.md", "- one\n\t- under\n\t\t- deep\n- two\n")],
        |_| {},
        |tine| {
            let (mut row, mut plugin) = (Row::of(tine), Plugin::of(tine));
            let a = page(tine, "a");
            let [one, under, deep, two] = a.blocks().map(|b| b.id).collect::<Vec<_>>()[..] else { panic!() };
            plugin.may_change = MayChange::Block { page: a.id, block: one };
            let puts = |text: &str, under, after| {
                let place = Some(Place { page: a.id, under, after });
                What::Add(Add { page: a.id, place, text: text.into(), author: None, sent: None })
            };
            let moves = |block, under, after| {
                What::Move(Move { page: a.id, blocks: vec![block], to: Place { page: a.id, under, after } })
            };
            let cause = presses(tine, &mut row, &plugin);
            plugin.does(tine, Some(cause), puts("- first\n\t- more", Some(one), Some(under))).unwrap();
            plugin.does(tine, Some(cause), puts("- beside deep", Some(under), Some(deep))).unwrap();
            let goes_on = types_in(tine, "a", 4, " and on");
            plugin.does(tine, Some(cause), goes_on).unwrap();
            let all = "- one\n\t- under\n\t\t- deep\n\t\t- beside deep\n\t- first and on\n\t\t- more\n- two\n";
            assert_eq!(text(tine, "a"), all);
            let first = page(tine, "a").blocks().nth(4).unwrap().id;
            let refused = [
                puts("- below", None, Some(one)),
                moves(first, None, Some(two)),
                moves(deep, Some(first), None),
                moves(two, None, None),
                moves(two, Some(one), Some(under)),
                types_in(tine, "a", 1, " no"),
            ];
            for what in refused {
                assert_eq!(plugin.does(tine, Some(cause), what.clone()), Err(Reason::NotAllowed), "{what:?}");
                assert_eq!(text(tine, "a"), all);
            }
            // another run finds it there like anything else
            let another = presses(tine, &mut row, &plugin);
            let in_first = types_in(tine, "a", 4, " no");
            assert_eq!(plugin.does(tine, Some(another), in_first), Err(Reason::NotAllowed));
            plugin.is_over(tine, another);
            // taken back and done again, the run is the same
            assert_eq!(does(tine, &mut row, undo()), "done");
            assert_eq!(text(tine, "a"), "- one\n\t- under\n\t\t- deep\n- two\n");
            assert_eq!(does(tine, &mut row, redo()), "done");
            let goes_on = types_in(tine, "a", 4, " again");
            plugin.does(tine, Some(cause), goes_on).unwrap();
            closes(tine);
        },
    );
}

/// One thing he did: its place in the order of asking, and the words that came by it.
#[derive(Clone, Debug)]
struct Asked {
    at: usize,
    says: Vec<String>,
    /// Of a press, and whether nothing came of it yet.
    cause: Option<(Cause, bool)>,
}

/// Letters, presses, answers that come late, often or never, Undo and Redo, in two windows and any order: the last thing he asked
/// for goes first, whenever it was done.
#[test]
fn undo_by_chance_beside_presses() {
    for seed in 1..=80u64 {
        lives(move |tine| {
            let mut chance = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut below = move |n: usize| {
                chance ^= chance << 13;
                chance ^= chance >> 7;
                chance ^= chance << 17;
                (chance % n as u64) as usize
            };
            let (mut rows, mut plugin) = ([Row::of(tine), Row::of(tine)], Plugin::of(tine));
            let (mut done, mut undone): (Vec<Asked>, Vec<Asked>) = (vec![], vec![]);
            let (mut taken_back, mut every) = (BTreeSet::new(), vec![]);
            let mut did = vec![];
            for at in 0..40 {
                let row = &mut rows[below(2)];
                let deeds = ["types", "presses", "answers", "answers", "answers", "undoes", "undoes", "redoes"];
                let deed = deeds[below(deeds.len())];
                did.push(deed);
                let word = format!("w{at}.");
                match deed {
                    "types" => {
                        writes(tine, row, &format!(" {word}"));
                        done.push(Asked { at, says: vec![word], cause: None });
                        undone.clear();
                    }
                    "presses" => {
                        let cause = presses(tine, row, &plugin);
                        every.push(cause);
                        done.push(Asked { at, says: vec![], cause: Some((cause, true)) });
                    }
                    "answers" if !every.is_empty() => {
                        let cause = every[below(every.len())];
                        let answer = plugin.adds(tine, cause, &word);
                        let is_its = |a: &&mut Asked| a.cause.is_some_and(|(c, _)| c == cause);
                        if let Some(its) = done.iter_mut().find(is_its) {
                            assert_eq!(answer, Ok(()), "seed {seed}: {did:?}");
                            its.says.push(word);
                            if its.cause.replace((cause, false)) == Some((cause, true)) {
                                let at = its.at;
                                undone.retain(|u| u.at > at);
                            }
                        } else {
                            assert!(taken_back.contains(&(cause.sender, cause.number)));
                            assert_eq!(answer, Err(Reason::TakenBack), "seed {seed}: {did:?}");
                        }
                    }
                    "undoes" => {
                        let answer = does(tine, row, undo());
                        let went = done.pop();
                        assert_eq!(
                            answer,
                            if went.is_some() { "done" } else { "NothingToUndo" },
                            "seed {seed}: {did:?}"
                        );
                        if let Some((cause, _)) = went.as_ref().and_then(|w| w.cause) {
                            taken_back.insert((cause.sender, cause.number));
                        }
                        let can_come_back = |w: &Asked| !matches!(w.cause, Some((_, true)));
                        undone.extend(went.filter(can_come_back).map(|w| Asked { at, ..w }));
                    }
                    "redoes" => {
                        let answer = does(tine, row, redo());
                        let back = undone.pop();
                        assert_eq!(
                            answer,
                            if back.is_some() { "done" } else { "NothingToRedo" },
                            "seed {seed}: {did:?}"
                        );
                        done.extend(back.map(|b| Asked { at, ..b }));
                    }
                    _ => {}
                }
                let says = [text(tine, "a"), text(tine, "b")].concat();
                let there: BTreeSet<&str> = says.split_ascii_whitespace().filter(|w| w.starts_with('w')).collect();
                let wanted: BTreeSet<&str> = done.iter().flat_map(|a| a.says.iter().map(String::as_str)).collect();
                assert_eq!(there, wanted, "seed {seed}: {did:?}");
            }
            closes(tine);
        });
    }
}

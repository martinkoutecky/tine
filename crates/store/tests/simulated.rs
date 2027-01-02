//! The store in the simulated world: every call refused, every moment a kill, a loss of power, another program.
//!
//! Each test is one situation, gone through in every way with few disasters and by chance with more. `TIMES=20` makes
//! twenty times as many runs.

#[allow(unreachable_pub)]
mod caller;

use caller::{Deed::*, *};
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use store::Sizes;

type Checked = Result<(), String>;

const A: &str = "pages/a.md";
const B: &str = "pages/b.md";
const A_PATH: &str = "/graph/pages/a.md";

/// All that one page goes through; and what goes over several files.
const EDITS: &[Deed] = &[Type(A, "- mine"), Pause(1500), Type(A, "- more")];
const ACTS: &[Deed] = &[Move("- two", A, B), Type("pages/new.md", "- new"), Delete(B)];
const SWAP: &[Deed] = &[Swap(("- two", A), ("- bee", B)), Type(A, "- mine")];
const ANEW: &[Deed] = &[Type(A, "- mine"), Anew(A, "- new"), Pause(1000), Type(A, "- more")];
/// Another program writes while these are saved.
const BESIDE: &[Deed] = &[Type(A, "- mine"), Pause(1100), Type(A, "- more"), Pause(1100)];
const DELETION: &[Deed] = &[Type(A, "- mine"), Pause(1000), Delete(A)];

const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 20_000 };
const KILLS: Limits = Limits { kills: 2, ..NOTHING };
const POWER: Limits = Limits { power_losses: 1, kills: 1, ..NOTHING };
const FAULTS: Limits = Limits { faults: 2, kills: 1, ..NOTHING };
const ONE_KILL: Limits = Limits { kills: 1, ..NOTHING };

/// What may happen in one run.
#[derive(Clone, Copy)]
struct Case {
    drive: fn() -> Settings,
    /// The drive of Tine's own folder.
    home: fn() -> Settings,
    deeds: &'static [Deed],
    others: fn(&mut Sim),
    limits: Limits,
    sizes: Sizes,
    /// What the caller believes at the end is what the files hold.
    tells: bool,
    /// How often D9 may be waited for, at most.
    waits: usize,
    /// A page's history is a place where one finds a text, too.
    in_history: bool,
}

const USUAL: Case = Case {
    drive: Settings::ext4,
    home: Settings::ext4,
    deeds: EDITS,
    others: nobody,
    limits: KILLS,
    sizes: SMALL,
    tells: true,
    waits: usize::MAX,
    in_history: false,
};

impl Case {
    /// A graph with two pages, Tine and the others in it, and the question what became of all texts.
    fn run(&self, sim: &mut Sim) -> Checked {
        let env = sim.env();
        env.set("/", |s| *s = (self.home)());
        env.mount("/graph", (self.drive)()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n- two\n");
        env.put("/graph/pages/b.md", "- bee\n");
        let believed = Shared::default();
        sim.program("tine", tine(self.sizes, self.deeds, believed.clone()));
        (self.others)(sim);
        sim.limits = self.limits;
        sim.run()?;
        // What could not be removed goes at the next start.
        if self.tells {
            settled(sim, &believed.borrow(), self.limits.faults == 0)?;
        }
        let waits = believed.borrow().messages.iter().filter(|m| m.starts_with("Waiting")).count();
        if waits > self.waits {
            return Err(format!("waited {waits} times"));
        }
        let mut places = places(sim);
        places.extend(self.in_history.then(|| Place::plain(DRAWERS)));
        sim.check(&places, Duration::ZERO)
    }

    /// Every run with up to two disasters, and if there are few with three, as far as `RUNS` go: first with the threads in
    /// a fixed order, which gets further, then in any. Then some by chance, with as many as may be.
    fn try_all(&self) {
        const RUNS: usize = 1500;
        let in_turn = Case { limits: Limits { in_turn: true, ..self.limits }, ..*self };
        let mut is_complete = true;
        for (case, most) in [(&in_turn, 2), (&in_turn, 3), (self, 2)] {
            if most == 3 && !is_complete {
                continue;
            }
            let searched = every(&|sim: &mut Sim| case.run(sim), most, RUNS * times());
            is_complete = searched.complete;
            let (order, all) =
                (if case.limits.in_turn { "in turn" } else { "in any order" }, ["not all", "all there are"]);
            println!("up to {most}, {order}: {} runs, {}", searched.runs, all[usize::from(is_complete)]);
            if let Some(failure) = searched.failure {
                panic!("{order}: {failure}");
            }
        }
        if let Some(failure) = by_chance(&|sim: &mut Sim| self.run(sim), 0..(RUNS / 4 * times()) as u64) {
            panic!("by chance: {failure}");
        }
    }
}

fn times() -> usize {
    std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1)
}

fn nobody(_: &mut Sim) {}

fn logseq(sim: &mut Sim) {
    sim.other("logseq", |env| {
        env.sleep(Duration::from_millis(1000 + 25 * env.choose(8) as u64));
        drop(actors::logseq(env, A_PATH.as_ref(), &actors::adding("- theirs")));
    });
}

fn editor(sim: &mut Sim) {
    sim.other("editor", |env| {
        env.sleep(Duration::from_millis(1000 + 25 * env.choose(8) as u64));
        drop(actors::editor_by_rename(env, A_PATH.as_ref(), &actors::adding("- theirs")));
    });
}

fn refusing(settings: Settings) -> Settings {
    use Fault::*;
    Settings { faults: vec![NoSpace, Denied, Busy, Io, LostAnswer], ..settings }
}

#[test]
fn an_ordinary_day() {
    let deeds: &[Deed] = &[
        Type(A, "- mine"),
        Pause(400),
        Type(A, "- more"),
        Move("- two", A, B),
        Type("pages/new.md", "- new"),
        Look(A),
        Delete(B),
    ];
    for drive in [Settings::plain, Settings::ext4, Settings::apfs, Settings::nfs, Settings::android, Settings::exfat] {
        if let Some(failure) = replay(&|sim| Case { drive, deeds, limits: NOTHING, ..USUAL }.run(sim), &[]) {
            panic!("{failure}");
        }
    }
}

/// Killed at every call, and again while it recovers.
mod killed {
    use super::*;
    #[test]
    fn two_that_give_to_each_other() {
        Case { deeds: SWAP, ..USUAL }.try_all();
    }
    #[test]
    fn edits() {
        USUAL.try_all();
    }
    #[test]
    fn acts() {
        Case { deeds: ACTS, ..USUAL }.try_all();
    }
    #[test]
    fn edits_without_swap() {
        Case { drive: Settings::android, ..USUAL }.try_all();
    }
    #[test]
    fn acts_without_swap() {
        Case { drive: Settings::android, deeds: ACTS, ..USUAL }.try_all();
    }
    #[test]
    fn one_file_twice_in_an_act() {
        Case { deeds: ANEW, ..USUAL }.try_all();
        Case { drive: Settings::android, deeds: ANEW, ..USUAL }.try_all();
    }
}

/// The power goes at every call: what was not flushed is gone, or half of it.
mod power_lost {
    use super::*;
    #[test]
    fn two_that_give_to_each_other() {
        Case { drive: Settings::plain, deeds: SWAP, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn edits() {
        Case { drive: Settings::plain, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn acts() {
        Case { drive: Settings::plain, deeds: ACTS, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn edits_without_swap() {
        Case { drive: Settings::exfat, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn acts_without_swap() {
        Case { drive: Settings::exfat, deeds: ACTS, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn one_file_twice_in_an_act() {
        Case { drive: Settings::plain, deeds: ANEW, limits: POWER, ..USUAL }.try_all();
        Case { drive: Settings::exfat, deeds: ANEW, limits: POWER, ..USUAL }.try_all();
    }
    #[test]
    fn beside_another_program() {
        let limits = Limits { power_losses: 1, ..NOTHING };
        Case { drive: Settings::plain, deeds: DELETION, others: careful, limits, ..USUAL }.try_all();
        Case { drive: Settings::plain, deeds: BESIDE, others: careful, limits, ..USUAL }.try_all();
    }
    /// What the user deletes there is what somebody else has just written: the log has never seen it.
    #[test]
    fn a_deletion_without_swap() {
        let limits = Limits { power_losses: 1, ..NOTHING };
        for others in [nobody, careful] {
            Case { drive: Settings::exfat, deeds: DELETION, others, limits, ..USUAL }.try_all();
        }
    }
    /// Another program has written the very text we were about to write; that it stands there is not on the medium yet.
    #[test]
    fn the_same_text() {
        let others = |sim: &mut Sim| {
            sim.other("the same", |env| {
                env.sleep(Duration::from_millis(100 + 100 * env.choose(12) as u64));
                write_beside(env, "- one\n- two\n- mine\n");
            });
        };
        let limits = Limits { power_losses: 1, ..NOTHING };
        Case { drive: Settings::plain, deeds: &[Type(A, "- mine")], others, limits, ..USUAL }.try_all();
    }
    /// Typed and deleted, and before either is done another program writes the page and the power goes. If nothing but its
    /// path says then that this is the same graph (N1), nothing owed goes into a file that has changed.
    #[test]
    fn a_deletion_of_a_graph_known_by_its_path() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_millis(700));
                env.edit(A_PATH, |old| format!("{old}- theirs\n"));
            });
        };
        const DEEDS: &[Deed] = &[Type(A, "- mine"), Pause(480), Delete(A)];
        let limits = Limits { power_losses: 1, ..NOTHING };
        Case { drive: Settings::android, deeds: DEEDS, others, limits, ..USUAL }.try_all();
    }
    /// Another program has rewritten a page, and that is not on the medium yet when a line moves from there to another page.
    /// Its old text may not come back once the act counts: the line could then stand on both (M5).
    #[test]
    fn a_move_from_what_another_wrote() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_millis(1500));
                let old = env.text(A_PATH).unwrap();
                let new = old.replace("- one\n", "");
                env.meant(&old, &new);
                write_beside(env, &new);
            });
        };
        const DEEDS: &[Deed] = &[Type(A, "- mine"), Pause(2500), Move("- mine", A, B)];
        let limits = Limits { power_losses: 1, in_turn: true, ..NOTHING };
        let case = Case { drive: Settings::plain, deeds: DEEDS, others, limits, ..USUAL };
        let situation = |sim: &mut Sim| {
            case.run(sim)?;
            let on = |path: &str, line: &str| sim.env().text(path).unwrap_or_default().contains(line);
            let is_moved = on("/graph/pages/b.md", "- mine");
            let is_well = !is_moved || !on(A_PATH, "- one") && !on(A_PATH, "- mine");
            if is_well { Ok(()) } else { Err("moved from a text that is no longer there".into()) }
        };
        let searched = every(&situation, 3, 6000 * times());
        if let Some(failure) = searched.failure {
            panic!("{failure}");
        }
    }
    /// What was taken from the file by a torn rename comes back, also if its errand is struck out.
    #[test]
    fn and_then_struck_out() {
        const TYPED: &[Deed] = &[Type(A, "- mine"), NextLife, StrikeOut(A)];
        const DELETED: &[Deed] = &[Delete(A), NextLife, StrikeOut(A)];
        for deeds in [TYPED, DELETED] {
            Case { drive: Settings::exfat, deeds, limits: POWER, ..USUAL }.try_all();
        }
    }
}

/// Another program writes into the file that we have just put in its place, and then the power takes our rename back: his
/// text lies under our number, and nothing of ours was done (M8, H42).
mod written_into_our_file {
    use super::*;
    const TWICE: Limits = Limits { power_losses: 2, ..NOTHING };
    const NEW: &str = "/graph/pages/new.md";

    /// As soon as the file holds this, before our next call, it is written anew in place, and not flushed.
    fn as_soon_as(env: &Env, path: &str, holds: &str, new: fn(&str) -> String) {
        if env.wait_for_text(path, holds, Duration::from_secs(60)) {
            env.edit(path, new);
        }
    }

    fn check(case: Case, is_well: fn(&Env) -> Checked) {
        let situation = |in_turn| {
            let case = Case { limits: Limits { in_turn, ..case.limits }, ..case };
            move |sim: &mut Sim| {
                case.run(sim)?;
                is_well(&sim.env())
            }
        };
        for (in_turn, most) in [(true, 4), (false, 3)] {
            let searched = every(&situation(in_turn), most, 3000 * times());
            println!("{} runs{}", searched.runs, if searched.complete { ", all there are" } else { "" });
            if let Some(failure) = searched.failure {
                panic!("{failure}");
            }
        }
        if let Some(failure) = by_chance(&situation(false), 0..(500 * times()) as u64) {
            panic!("by chance: {failure}");
        }
    }

    /// The page stands under its new name or its old one, not in the trash alone.
    #[test]
    fn a_page_that_is_renamed() {
        let stands = |env: &Env| {
            let is_there = [A_PATH, NEW].iter().any(|path| env.text(path).is_some());
            if is_there { Ok(()) } else { Err("the page is nowhere but in the trash".into()) }
        };
        let empties = |sim: &mut Sim| sim.other("editor", |env| as_soon_as(env, NEW, "- one", |_| String::new()));
        let adds = |sim: &mut Sim| {
            sim.other("editor", |env| as_soon_as(env, NEW, "- one", |old| format!("{old}- theirs\n")));
        };
        for drive in [Settings::plain, Settings::ext4, Settings::exfat] {
            for others in [empties, adds] {
                let case = Case { drive, deeds: &[NewName(A, "pages/new.md")], others, limits: TWICE, ..USUAL };
                check(case, stands);
            }
        }
    }

    /// Typed, then the page is deleted, and both are still owed: what was typed is found in the trash or the kept texts.
    #[test]
    fn a_page_that_is_deleted() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| as_soon_as(env, A_PATH, "- mine", |_| "- one\n- two\n- theirs\n".into()));
        };
        let is_found = |env: &Env| {
            let files = env.files("/").into_iter().filter(|f| f.ends_with(".md") || f.contains("/kept/"));
            let is_typed = files.filter_map(|f| env.text(&f)).any(|text| text.contains("- mine"));
            // Or the page was not deleted at all.
            let is_there = is_typed || env.text(A_PATH).is_some();
            if is_there { Ok(()) } else { Err("what was typed is nowhere".into()) }
        };
        const DEEDS: &[Deed] = &[Type(A, "- mine"), Pause(480), Delete(A)];
        for drive in [Settings::exfat, Settings::android] {
            check(Case { drive, deeds: DEEDS, others, limits: TWICE, ..USUAL }, is_found);
        }
    }

    /// Another program removes the page that is just being deleted, so its text gets into the trash as a copy of ours. A loss
    /// of power must not leave that copy on its way there.
    #[test]
    fn a_page_that_is_deleted_by_both() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_millis(500));
                env.remove(Path::new(A_PATH)).unwrap();
            });
        };
        // The kill: after the deletion counts as done, and before the copy that a loss of power brought back is thrown away.
        for limits in [TWICE, Limits { kills: 1, ..TWICE }] {
            for drive in [Settings::exfat, Settings::android, Settings::plain] {
                check(Case { drive, deeds: &[Delete(A)], others, limits, ..USUAL }, |_| Ok(()));
            }
        }
    }
}

/// Waits until Tine has a text ready to be put in its place, and then some calls more.
fn as_it_is_saved(env: &Env) {
    env.sleep(Duration::from_millis(490)); // before that nothing is saved
    for _ in 0..5000 {
        if !env.files("/graph/logseq/.tine-tmp").is_empty() {
            break;
        }
        env.sleep(Duration::from_micros(100));
    }
    env.sleep(Duration::from_micros(50 * env.choose(40) as u64));
}

/// Like a sync service: quick, and what it has written it has flushed. So nothing of it may go with the power.
fn careful(sim: &mut Sim) {
    sim.other("careful", |env| {
        env.sleep(Duration::from_millis(1000 + 200 * env.choose(8) as u64));
        let Some(old) = env.text(A_PATH) else { return };
        let new = format!("{old}- theirs\n");
        env.meant(&old, &new);
        write_beside(env, &new);
        env.flush_folder("/graph/pages".as_ref()).unwrap();
    });
}

/// A new file, flushed, takes the place of the page's; the name is not flushed.
fn write_beside(env: &Env, text: &str) {
    let [beside, page] = ["/graph/pages/.beside", A_PATH].map(Path::new);
    let file = env.open(beside, Open { write: true, make: Make::New, ..Open::default() }).unwrap();
    write_all(env, &file, 0, text.as_bytes()).unwrap();
    env.flush(&file).unwrap();
    env.rename(beside, page, Rename::Over).unwrap();
}

/// Another program changes a page while Tine saves it. What it wrote, and what the user wrote, both stand afterwards.
mod beside {
    use super::*;
    #[test]
    fn logseq_and_edits() {
        Case { deeds: BESIDE, others: logseq, limits: ONE_KILL, ..USUAL }.try_all();
    }
    #[test]
    fn an_editor_and_edits() {
        Case { deeds: BESIDE, others: editor, limits: ONE_KILL, ..USUAL }.try_all();
    }
    #[test]
    fn logseq_and_a_deletion() {
        Case { deeds: DELETION, others: logseq, limits: ONE_KILL, ..USUAL }.try_all();
    }
    #[test]
    fn an_editor_and_a_deletion() {
        Case { deeds: DELETION, others: editor, limits: ONE_KILL, ..USUAL }.try_all();
    }
    /// The user deletes a page, and before that is done somebody else removes the file: it is in the trash all the same.
    #[test]
    fn a_removal_and_a_deletion() {
        let remover = |sim: &mut Sim| {
            sim.other("remover", |env| {
                let sometime = Duration::from_millis(100 * env.choose(25) as u64);
                // Or between two calls of the deletion.
                let just_then = Duration::from_micros(1_002_000 + 25 * env.choose(40) as u64);
                env.sleep(if env.choose(2) == 0 { sometime } else { just_then });
                drop(env.remove(A_PATH.as_ref()));
            });
        };
        Case { deeds: &[Delete(A)], others: remover, limits: ONE_KILL, ..USUAL }.try_all();
    }
    /// Between the last look and the rename nobody can be stopped there; but whoever writes before the last look is seen.
    #[test]
    fn an_editor_where_there_is_no_swap() {
        let sizes = Sizes { save_takes: Duration::from_millis(500), ..SMALL };
        Case { drive: Settings::exfat, deeds: BESIDE, others: editor, limits: NOTHING, sizes, ..USUAL }.try_all();
    }
    /// It writes back a shorter text, and goes on writing: that is no delivery in pieces, and Tine does not wait for its end
    /// (D9).
    #[test]
    fn one_that_takes_lines_out_and_never_rests() {
        let others = |sim: &mut Sim| {
            sim.other("restless", |env| {
                env.sleep(Duration::from_millis(200));
                for n in 0..30 {
                    let first = format!("- one {n}\n");
                    env.edit(A_PATH, |old| match n {
                        0 => first,
                        _ => format!("{first}{}", old.split_once('\n').map_or("", |(_, rest)| rest)),
                    });
                    env.sleep(Duration::from_millis(700));
                }
            });
            sim.other("reader", |env| {
                env.sleep(Duration::from_secs(8));
                let text = env.text(A_PATH).unwrap_or_default();
                assert!(text.contains("- mine"), "after eight seconds: {text:?}");
            });
        };
        Case { deeds: &[Type(A, "- mine")], others, limits: NOTHING, tells: false, ..USUAL }.try_all();
    }
    /// It takes out the last line, just as the user types, however slow the system is. That is waited for once (D9).
    #[test]
    fn one_that_takes_out_the_last_line() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_micros(3000 + 50 * env.choose(40) as u64));
                env.edit(A_PATH, |_| String::new());
                env.edit(A_PATH, |_| "- one\n".into());
                env.removed_for_good("- two");
            });
        };
        let limits = Limits { laggards: true, ..NOTHING };
        Case { deeds: &[Type(A, "- mine")], others, limits, waits: 1, tells: false, ..USUAL }.try_all();
    }
    /// It is gone before we have looked at our own work.
    #[test]
    fn one_that_removes_what_we_have_just_saved() {
        let others = |sim: &mut Sim| {
            sim.other("files", |env| {
                if env.wait_for_text(A_PATH, "- mine", Duration::from_secs(60)) {
                    env.meant(&env.text(A_PATH).unwrap(), "");
                    env.remove(A_PATH.as_ref()).unwrap();
                }
            });
        };
        for drive in [Settings::ext4, Settings::exfat] {
            Case { drive, deeds: &[Type(A, "- mine")], others, limits: ONE_KILL, ..USUAL }.try_all();
        }
    }
    /// A folder can't be listed at first. When it can, half a minute later, the user is just writing on a page of it that we
    /// don't know yet; the other program writes there as soon as ours is in place.
    #[test]
    fn one_that_writes_where_we_have_not_read() {
        const PAGE: &str = "/graph/pages/b.md";
        let others = |sim: &mut Sim| {
            sim.env().set_allowed("/graph/pages", false, true).unwrap();
            sim.other("editor", |env| {
                env.sleep(Duration::from_secs(1));
                env.set_allowed("/graph/pages", true, true).unwrap();
                if env.wait_for_text(PAGE, "- mine", Duration::from_secs(90)) {
                    env.edit(PAGE, |old| format!("{old}- his\n"));
                }
            });
        };
        let deeds = &[Pause(30_000), Type(B, "- mine")];
        Case { drive: Settings::plain, deeds, others, limits: NOTHING, ..USUAL }.try_all();
    }
    /// We look just when it has emptied the file to write it anew. What it writes comes so soon after that no clock of ours
    /// tells the two apart; the five seconds are not waited for twice.
    #[test]
    fn one_that_is_seen_in_the_middle() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_micros(1_000_000 + 50 * env.choose(12) as u64));
                env.edit(A_PATH, |_| String::new());
                env.sleep(Duration::from_micros(50 * env.choose(12) as u64));
                env.edit(A_PATH, |_| "- one\n".into());
                env.removed_for_good("- two");
                env.sleep(Duration::from_secs(8));
                assert_eq!(env.text(A_PATH).as_deref(), Some("- one\n- mine\n"), "after eight seconds");
            });
        };
        const DEEDS: &[Deed] = &[Pause(1000), Type(A, "- mine"), Look(A)];
        Case { deeds: DEEDS, others, limits: NOTHING, ..USUAL }.try_all();
    }
    /// It takes out the line that the first of our two errands takes out too: that one is done then, and the second goes on
    /// from there.
    #[test]
    fn one_that_did_the_first_of_two() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_millis(200));
                env.edit(A_PATH, |old| old.replace("- two\n", ""));
            });
        };
        const DEEDS: &[Deed] = &[Pause(400), Move("- two", A, B), Type(A, "- mine")];
        for drive in [Settings::ext4, Settings::android] {
            Case { drive, deeds: DEEDS, others, limits: ONE_KILL, ..USUAL }.try_all();
        }
    }
    /// The length comes first, and the blocks one by one, not in their order, as some drives and tools do it. Nobody is told
    /// of a text with holes in it.
    #[test]
    fn one_that_fills_a_file_in_blocks() {
        let others = |sim: &mut Sim| {
            sim.other("network", |env| {
                env.sleep(Duration::from_millis(100 + 400 * env.choose(6) as u64));
                let mut text: Vec<u8> = env.text(A_PATH).unwrap_or_default().into_bytes();
                text.extend(b"- theirs\n");
                let blocks: Vec<_> = (0..text.len()).step_by(8).map(|at| at..(at + 8).min(text.len())).collect();
                let mut there = vec![0; text.len()];
                for block in blocks.iter().skip(1).step_by(2).chain(blocks.iter().step_by(2)) {
                    there[block.clone()].copy_from_slice(&text[block.clone()]);
                    env.edit(A_PATH, |_| String::from_utf8(there.clone()).unwrap());
                    env.sleep(Duration::from_secs(1));
                }
            });
        };
        let deeds = &[Type(A, "- mine"), Pause(1100), Type(A, "- more"), Pause(1100), Type(A, "- last"), Pause(12_000)];
        let case = Case { deeds, others, limits: NOTHING, ..USUAL };
        let situation = |sim: &mut Sim| {
            case.run(sim)?;
            let text = sim.env().text(A_PATH).unwrap_or_default();
            if text.contains('\0') { Err(format!("holes: {text:?}")) } else { Ok(()) }
        };
        if let Some(failure) = every(&situation, 2, 1000).failure {
            panic!("{failure}");
        }
    }
    /// Both make the same new page, at the same moment.
    #[test]
    fn a_new_page_of_both() {
        let others = |sim: &mut Sim| {
            sim.other("other", |env| {
                as_it_is_saved(env);
                env.edit("/graph/pages/new.md", |old| format!("{old}- theirs\n"));
            });
        };
        Case { deeds: &[Type("pages/new.md", "- mine")], others, limits: ONE_KILL, ..USUAL }.try_all();
    }
}

/// Every call may be refused, or fail though it was done.
mod refused {
    use super::*;
    #[test]
    fn edits() {
        Case { drive: || refusing(Settings::ext4()), limits: FAULTS, ..USUAL }.try_all();
    }
    #[test]
    fn acts() {
        Case { drive: || refusing(Settings::ext4()), deeds: ACTS, limits: FAULTS, ..USUAL }.try_all();
    }
    /// Also on a page whose folder can't be listed yet: the deletion has nothing in the file to take along.
    #[test]
    fn one_file_twice_in_an_act() {
        Case { drive: || refusing(Settings::ext4()), deeds: ANEW, limits: FAULTS, ..USUAL }.try_all();
    }
    /// The drive of the log. What was refused stays undone, also after a start that finds the line in the log after all.
    #[test]
    fn the_log_of_edits() {
        Case { home: || refusing(Settings::ext4()), limits: FAULTS, ..USUAL }.try_all();
    }
    #[test]
    fn the_log_of_acts() {
        Case { home: || refusing(Settings::ext4()), deeds: ACTS, limits: FAULTS, ..USUAL }.try_all();
    }
    /// The line of an act fails to be flushed, and there is no room for a new log: the act is refused, and does not come
    /// back at the next start. The drive is well while Tine starts, so that all runs with two disasters can be had.
    #[test]
    fn a_line_in_doubt() {
        fn later(sim: &mut Sim) {
            sim.other("the drive", |env| {
                env.sleep(Duration::from_millis(400));
                env.set("/", |s| (s.space, s.faults) = (Some(0), vec![Fault::Io]));
                env.sleep(Duration::from_millis(500));
                env.set("/", |s| (s.space, s.faults) = (None, vec![]));
            });
        }
        const DEEDS: &[Deed] = &[Pause(500), Move("- two", A, B), Pause(300), Type(A, "- mine")];
        for home in [Settings::ext4, Settings::plain] {
            let limits = Limits { faults: 1, ..ONE_KILL };
            Case { home, deeds: DEEDS, others: later, limits, ..USUAL }.try_all();
        }
    }
    #[test]
    fn edits_without_swap() {
        Case { drive: || refusing(Settings::android()), limits: FAULTS, ..USUAL }.try_all();
    }
    #[test]
    fn acts_without_swap() {
        Case { drive: || refusing(Settings::android()), deeds: ACTS, limits: FAULTS, ..USUAL }.try_all();
    }
}

/// Killed and refused on drives with habits of their own.
mod other_drives {
    use super::*;
    const MANY: &[Deed] =
        &[Type(A, "- mine"), Pause(1200), Move("- two", A, B), Delete(B), Type("pages/new.md", "- new")];
    fn on(drive: fn() -> Settings) {
        Case { drive, deeds: MANY, limits: Limits { power_losses: 1, faults: 1, ..NOTHING }, ..USUAL }.try_all();
        Case { drive, deeds: BESIDE, others: editor, limits: ONE_KILL, ..USUAL }.try_all();
    }
    #[test]
    fn apfs() {
        on(|| refusing(Settings::apfs()));
    }
    #[test]
    fn ntfs() {
        on(|| refusing(Settings::ntfs()));
    }
    #[test]
    fn nfs() {
        on(|| refusing(Settings::nfs()));
    }
    #[test]
    fn exfat() {
        on(|| refusing(Settings::exfat()));
    }
}

/// Names that some drives take for one (M6, S083).
mod nearly_one_name {
    use super::*;
    const OTHER: &str = "pages/A.md";
    const OTHER_PATH: &str = "/graph/pages/A.md";
    const RENAMED: &[Deed] = &[Type(A, "- mine"), Pause(1200), NewName(A, OTHER)];
    const DRIVES: [fn() -> Settings; 5] =
        [Settings::ext4, Settings::apfs, Settings::ntfs, Settings::android, Settings::exfat];

    fn check(case: Case, is_well: impl Fn(&Env) -> Checked) {
        for (in_turn, most) in [(true, 2), (false, 2)] {
            let case = Case { limits: Limits { in_turn, ..case.limits }, ..case };
            let situation = |sim: &mut Sim| {
                case.run(sim)?;
                is_well(&sim.env())
            };
            if let Some(failure) = every(&situation, most, 700 * times()).failure {
                panic!("{failure}");
            }
            if let Some(failure) = by_chance(&situation, 0..(150 * times()) as u64) {
                panic!("by chance: {failure}");
            }
        }
    }

    fn holds(env: &Env, path: &str, line: &str) -> bool {
        text_of(env, path).is_some_and(|text| text.contains(line))
    }

    /// One file is there in the end, under the one name or the other.
    fn is_one(env: &Env) -> Checked {
        let there = [A_PATH, OTHER_PATH].map(|path| text_of(env, path));
        let is_well = there.iter().flatten().count() == 1 && there.iter().flatten().all(|text| text.contains("- one"));
        if is_well { Ok(()) } else { Err(format!("a.md and A.md hold {there:?}")) }
    }

    #[test]
    fn the_user_changes_its_capitals() {
        for drive in DRIVES {
            let run = |sim: &mut Sim| {
                Case { drive, deeds: RENAMED, limits: NOTHING, ..USUAL }.run(sim)?;
                if holds(&sim.env(), OTHER_PATH, "- mine") { Ok(()) } else { Err("not renamed".into()) }
            };
            if let Some(failure) = replay(&run, &[]) {
                panic!("{failure}");
            }
            for limits in [KILLS, POWER, FAULTS] {
                check(Case { drive, deeds: RENAMED, limits, ..USUAL }, is_one);
            }
        }
    }

    /// Between the two another program brings the old spelling back, with a line of its own. Nothing of either is lost.
    #[test]
    fn and_the_old_one_comes_back() {
        let others = |sim: &mut Sim| {
            sim.other("sync", |env| {
                if env.wait_for_file(A_PATH, |text| text.is_none(), Duration::from_secs(60)) {
                    env.edit(A_PATH, |_| "- theirs\n".into());
                }
            });
        };
        let is_well = |env: &Env| {
            // In the kept texts, if only its path said after a start that this is the same graph (N1).
            let is_kept =
                || env.files("/home").iter().any(|f| f.contains("/kept/") && env.text(f).unwrap().contains("- one"));
            if [A_PATH, OTHER_PATH].iter().any(|path| holds(env, path, "- one")) || is_kept() {
                Ok(())
            } else {
                Err("the page is in the trash alone".into())
            }
        };
        for drive in DRIVES {
            for limits in [ONE_KILL, POWER] {
                check(Case { drive, deeds: RENAMED, others, limits, ..USUAL }, is_well);
            }
        }
    }

    /// He writes on the page before its old name is away, or after. It doesn't end in the trash alone, nor does his line.
    #[test]
    fn and_another_program_writes_meanwhile() {
        let others = |sim: &mut Sim| {
            sim.other("editor", |env| {
                env.sleep(Duration::from_millis(1200 + 10 * env.choose(16) as u64));
                for path in [A_PATH, OTHER_PATH] {
                    if env.text(path).is_some() {
                        return env.edit(path, |old| format!("{old}- theirs\n"));
                    }
                }
            });
        };
        let is_well = |env: &Env| {
            let is_there = |line| [A_PATH, OTHER_PATH].iter().any(|path| holds(env, path, line));
            let was_written = env.files("/graph").iter().any(|f| env.text(f).unwrap().contains("- theirs"));
            if is_there("- one") && (is_there("- theirs") || !was_written) {
                Ok(())
            } else {
                Err("the page or his line is in the trash alone".into())
            }
        };
        for drive in DRIVES {
            check(Case { drive, deeds: RENAMED, others, limits: ONE_KILL, ..USUAL }, is_well);
        }
    }

    /// It stays one page, under the name by which the caller knows it; where the drive tells the names apart, the one is gone
    /// and the other is there.
    #[test]
    fn another_program_changes_its_capitals() {
        let others = |sim: &mut Sim| {
            sim.other("files", |env| {
                env.sleep(Duration::from_millis(1000 + 25 * env.choose(8) as u64));
                env.rename(A_PATH.as_ref(), OTHER_PATH.as_ref(), Rename::Over).unwrap();
            });
        };
        const LATER: &[Deed] = &[Type(B, "- mine"), Pause(4000)];
        for drive in [Settings::ext4, Settings::apfs, Settings::ntfs, Settings::exfat] {
            check(Case { drive, deeds: LATER, others, limits: ONE_KILL, ..USUAL }, is_one);
            check(Case { drive, deeds: EDITS, others, limits: ONE_KILL, ..USUAL }, |_| Ok(()));
        }
    }

    /// Two pages, where the drive can tell them apart.
    #[test]
    fn both_are_pages() {
        // As long and as old as the first, so that only the folder can say that these are two.
        let others = |sim: &mut Sim| sim.env().put(OTHER_PATH, "- one\n- two\n");
        check(Case { deeds: &[Look(A), Look(OTHER), Type(A, "- mine")], others, ..USUAL }, |env| {
            let both = holds(env, A_PATH, "- one") && holds(env, OTHER_PATH, "- one");
            if both { Ok(()) } else { Err("one of the two is gone".into()) }
        });
        const BOTH: &[Deed] = &[Type(OTHER, "- other"), Pause(1200), Type(A, "- mine"), Type(OTHER, "- more")];
        check(Case { deeds: BOTH, ..USUAL }, |env| {
            let is_well =
                holds(env, A_PATH, "- one") && !holds(env, A_PATH, "- other") && !holds(env, OTHER_PATH, "- mine");
            if is_well { Ok(()) } else { Err("mixed up".into()) }
        });
    }

    /// The drive takes accents apart. That the page that we have made is listed under another name is no news.
    #[test]
    fn the_drive_has_its_own_spelling() {
        const DEEDS: &[Deed] =
            &[Type("pages/caf\u{e9}.md", "- mine"), Pause(3000), Type("pages/caf\u{e9}.md", "- more")];
        let drive = || Settings { accents: Accents::Decomposed, ..Settings::apfs() };
        let to_the_end = |sim: &mut Sim| {
            Case { drive, deeds: DEEDS, limits: NOTHING, ..USUAL }.run(sim)?;
            Err("all is well".into())
        };
        let story = replay(&to_the_end, &[]).unwrap().to_string();
        let is_told = story.lines().any(|line| line.contains("Listed") && line.contains("caf"));
        assert!(!is_told && story.contains("all is well"), "{story}");
        check(Case { drive, deeds: DEEDS, ..USUAL }, |env| {
            let pages = env.list(Path::new("/graph/pages")).unwrap();
            let is_well = pages.iter().filter(|one| one.name.starts_with("caf")).count() < 2;
            if is_well { Ok(()) } else { Err("two pages".into()) }
        });
    }
}

/// All of it together: threads that wake late, a clock that is set, another program, several deaths, calls that fail.
#[test]
fn all_at_once() {
    const LIMITS: Limits = Limits { kills: 3, faults: 2, clock_jumps: 1, laggards: true, ..NOTHING };
    const DEEDS: &[Deed] = &[Type(A, "- mine"), Pause(800), Move("- two", A, B), Pause(600), Delete(B), Type(A, "- z")];
    let ext4: fn() -> Settings = || Settings::ext4().troubled();
    let android: fn() -> Settings = || Settings::android().troubled();
    let case = Case { drive: ext4, deeds: DEEDS, others: logseq, limits: LIMITS, sizes: TINY, ..USUAL };
    // Killed it stays away for an hour, and the log forgets after ten minutes what a program as slow then writes over.
    let beside = Case { limits: Limits { kills: 0, ..LIMITS }, ..case };
    // What other programs have not flushed goes with the power, whatever Tine does; and where the drive has no swap, a
    // thread that sleeps long between its last look and the rename writes over what they did in between (D3).
    let alone = Case { others: nobody, limits: Limits { power_losses: 1, ..LIMITS }, ..case };
    for case in [beside, alone, Case { drive: android, ..alone }] {
        if let Some(failure) = by_chance(&|sim: &mut Sim| case.run(sim), 0..1500 * times() as u64) {
            panic!("{failure}");
        }
    }
}

/// Of what another program writes no notice comes at all: it is seen when Tine comes to the front (D12).
#[test]
fn notices_that_never_come() {
    fn drive() -> Settings {
        let usual = Settings::ext4();
        Settings { notices: Notices { missing: true, ..usual.notices }, ..usual }
    }
    // it writes when all of ours is saved, so nothing else leads Tine to the file
    let case = Case { drive, deeds: &[Type(A, "- mine")], others: logseq, limits: NOTHING, ..USUAL };
    if let Some(failure) = by_chance(&|sim: &mut Sim| case.run(sim), 0..400 * times() as u64) {
        panic!("{failure}");
    }
}

/// Logs so small that one is full after a change or two: new ones begin at every moment, also between a foreign
/// version and the entry that takes it in.
mod new_logs {
    use super::*;
    #[test]
    fn edits() {
        Case { sizes: TINY, ..USUAL }.try_all();
    }
    #[test]
    fn acts() {
        Case { sizes: TINY, deeds: ACTS, limits: POWER, drive: Settings::plain, ..USUAL }.try_all();
    }
    #[test]
    fn beside_logseq() {
        Case { sizes: TINY, deeds: BESIDE, others: logseq, limits: ONE_KILL, ..USUAL }.try_all();
    }
    #[test]
    fn refused() {
        let drive = || refusing(Settings::ext4());
        Case { sizes: TINY, drive, home: drive, limits: FAULTS, ..USUAL }.try_all();
    }
    /// An act that was refused, as its line had failed, does not come back with the power. And if a flush fails while the
    /// drawer is made, the next start does it.
    #[test]
    fn refused_and_then_the_power_lost() {
        let home = || refusing(Settings::plain());
        let limits = Limits { power_losses: 1, faults: 1, ..NOTHING };
        Case { sizes: TINY, drive: Settings::plain, home, deeds: ACTS, limits, ..USUAL }.try_all();
    }
}

/// The system refuses to watch folders, since other programs have used up what it allows (D12).
mod no_more_watches {
    use super::*;
    fn used_up(env: &Env) {
        env.set("/graph", |s| s.notices.used_up = true);
    }
    #[test]
    fn at_the_start() {
        let others = |sim: &mut Sim| {
            used_up(&sim.env());
            editor(sim);
        };
        Case { deeds: BESIDE, others, limits: ONE_KILL, ..USUAL }.try_all();
    }
    /// A folder made later is not watched, and still what changes in it is seen.
    #[test]
    fn later() {
        let others = |sim: &mut Sim| {
            sim.other("somebody", |env| {
                env.sleep(Duration::from_millis(1000 + 100 * env.choose(8) as u64));
                used_up(env);
                env.put("/graph/pages/later/c.md", "- sea\n");
                env.sleep(Duration::from_secs(10));
                env.edit("/graph/pages/later/c.md", |old| format!("{old}- more\n"));
            });
        };
        Case { others, limits: ONE_KILL, ..USUAL }.try_all();
    }
}

/// What was struck out never happens, also not after a kill; what had happened stays.
#[test]
fn struck_out() {
    let deeds: &[Deed] = &[Type(A, "- mine"), Pause(1200), Type(A, "- more"), StrikeOut(A), Delete(A), StrikeOut(A)];
    Case { deeds, ..USUAL }.try_all();
}

/// An act over two pages is struck out whole or not at all: not if one of them was written on since, or is saved.
#[test]
fn an_act_struck_out() {
    let deeds: &[Deed] = &[Move("- two", A, B), StrikeOut(A)];
    Case { deeds, ..USUAL }.try_all();
    let deeds: &[Deed] = &[Move("- two", A, B), Type(B, "- more"), StrikeOut(A), Type(A, "- mine")];
    Case { deeds, ..USUAL }.try_all();
}

/// Tine's drive is full for a while: the log takes nothing, and pages are saved without it.
mod no_room_for_the_log {
    use super::*;
    fn full_for_a_while(sim: &mut Sim) {
        sim.other("much else", |env| {
            env.sleep(Duration::from_millis(400));
            env.set("/", |s| s.space = Some(0));
            env.sleep(Duration::from_secs(20));
            env.set("/", |s| s.space = None);
        });
    }
    const TYPING: &[Deed] = &[
        Type(A, "- mine"),
        Pause(900),
        Type(A, "- more"),
        Pause(900),
        Type(A, "- still"),
        Pause(900),
        Type(B, "- there"),
        NextLife,
        Type(A, "- again"),
        Pause(900),
        Type(B, "- and here"),
    ];
    #[test]
    fn while_it_runs() {
        Case { deeds: TYPING, others: full_for_a_while, limits: ONE_KILL, sizes: TINY, ..USUAL }.try_all();
    }
    /// Then an older log goes on, or there has never been one.
    #[test]
    fn at_a_start() {
        Case { deeds: TYPING, others: full_for_a_while, limits: ONE_KILL, ..USUAL }.try_all();
    }
}

/// A drive that loses locks: a second Tine opens the graph while the first one works in it (D1).
#[test]
fn two_writers() {
    fn second(sim: &mut Sim) {
        let deeds: &[Deed] = &[Type(A, "- second"), Pause(1500), Type(B, "- too")];
        let tine = tine(SMALL, deeds, Shared::default());
        sim.program("second", move |env| {
            // Not in the same instant: at the very first start each would make a drawer of its own (later.tsv, first start).
            env.sleep(Duration::from_millis(20 + 20 * env.choose(60) as u64));
            tine(env);
        });
    }
    let home = || Settings { locks: Locks::NoEffect, ..Settings::ext4() };
    // Which of the two is the last to know is not told; so only the texts are looked at.
    Case { home, others: second, limits: ONE_KILL, tells: false, ..USUAL }.try_all();
}

/// The first one swaps its text for one that an editor has just written, and hears then that it is replaced: what came out
/// is put back, as the second one knows nothing of it (M3).
#[test]
fn two_writers_and_an_editor() {
    let others = |sim: &mut Sim| {
        for name in ["second", "editor"] {
            sim.program(name, move |env| {
                as_it_is_saved(env);
                if name == "editor" {
                    drop(actors::editor_by_rename(env, A_PATH.as_ref(), &actors::adding("- theirs")));
                } else {
                    tine(SMALL, &[Type(B, "- too")], Shared::default())(env);
                }
            });
        }
    };
    let home = || Settings { locks: Locks::NoEffect, ..Settings::ext4() };
    Case { home, others, deeds: &[Type(A, "- mine")], limits: NOTHING, tells: false, ..USUAL }.try_all();
}

/// What the user has deleted doesn't come back with the power: a torn rename leaves the file under both names.
#[test]
fn a_deletion_stays_done() {
    for drive in [Settings::plain, Settings::exfat] {
        let situation = |sim: &mut Sim| {
            Case { drive, deeds: &[Delete(A)], limits: POWER, ..USUAL }.run(sim)?;
            let env = sim.env();
            let is_in_trash = !env.files("/graph/logseq/.recycle").is_empty();
            if is_in_trash && env.text(A_PATH).is_some() { Err("the page is there again".into()) } else { Ok(()) }
        };
        if let Some(failure) = every(&situation, 2, 5000).failure {
            panic!("{failure}");
        }
    }
}

/// All that the other drives without a swap are asked, on Windows' own (`Settings::ntfs`): what Tine keeps beside the drawer
/// lies there too.
mod on_windows {
    use super::*;
    const NTFS: Case = Case { drive: Settings::ntfs, home: Settings::ntfs, ..USUAL };
    const ALL: &[&[Deed]] = &[EDITS, ACTS, SWAP, ANEW, DELETION];

    #[test]
    fn killed() {
        ALL.iter().for_each(|deeds| Case { deeds, ..NTFS }.try_all());
    }
    #[test]
    fn the_power_lost() {
        ALL.iter().for_each(|deeds| Case { deeds, limits: POWER, ..NTFS }.try_all());
    }
    #[test]
    fn refused() {
        let drive = || refusing(Settings::ntfs());
        for deeds in [EDITS, ACTS] {
            Case { drive, deeds, limits: FAULTS, ..NTFS }.try_all();
        }
    }
    #[test]
    fn the_log_refused() {
        let home = || refusing(Settings::ntfs());
        for deeds in [EDITS, ACTS] {
            Case { home, deeds, limits: FAULTS, ..NTFS }.try_all();
        }
    }
    #[test]
    fn beside_others() {
        for others in [logseq, editor] {
            for deeds in [BESIDE, DELETION] {
                Case { deeds, others, limits: ONE_KILL, ..NTFS }.try_all();
            }
        }
    }
    /// A virus scanner holds the page's file, now and then, for as long as it likes: late, and nothing is lost.
    #[test]
    fn a_scanner() {
        let others = |sim: &mut Sim| {
            sim.other("scanner", |env| {
                for _ in 0..4 {
                    env.sleep(Duration::from_millis(100 * (1 + env.choose(10)) as u64));
                    drop(actors::scanner(env, A_PATH.as_ref(), Duration::from_millis(400)));
                }
            });
        };
        for deeds in [BESIDE, DELETION, ACTS] {
            Case { deeds, others, limits: ONE_KILL, ..NTFS }.try_all();
        }
    }
    /// Some drive of Windows says that a rename is kept, and it isn't yet: an old text may come back, and the new one is in the
    /// page's history.
    #[test]
    fn names_that_are_lost_all_the_same() {
        let drive = || Settings { rename_is_kept: false, ..Settings::ntfs() };
        for deeds in [EDITS, ACTS, DELETION] {
            Case { drive, home: drive, deeds, limits: POWER, in_history: true, ..USUAL }.try_all();
        }
    }
}

/// Another folder is put in the place of the graph (M2): nothing is ever written into that one.
#[test]
fn another_graph_in_its_place() {
    let situation = |sim: &mut Sim| {
        let env = sim.env();
        env.put("/graph/pages/a.md", "- one\n");
        env.put("/other/pages/a.md", "- other\n");
        sim.program("tine", tine(SMALL, EDITS, Shared::default()));
        sim.other("somebody", |env| {
            env.sleep(Duration::from_millis(100 + 200 * env.choose(20) as u64));
            actors::swap_folder(env, "/graph".as_ref(), "/aside".as_ref(), "/other".as_ref()).unwrap();
        });
        sim.run()?;
        let written = env.files("/graph");
        match env.text("/graph/pages/a.md").as_deref() {
            Some("- other\n") if written == ["/graph/pages/a.md"] => Ok(()),
            text => Err(format!("{text:?} in {written:?}")),
        }
    };
    let searched = every(&situation, 2, 3000);
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

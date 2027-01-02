//! `TIMES=20` makes twenty times as many runs.

use sim_whole::*;
use sim_world::{Clock, Env, Limits, Locks, Settings, Sim};
use std::time::Duration;
use store::Sizes;

const BY_CHANCE: Case = Case { by_chance: 6, ..USUAL };

/// Or no failure could be run again: nothing in the core may go by the order of a hash map.
#[test]
fn a_run_is_the_same_each_time() {
    for seed in 0..40 {
        let once = || sim_world::story_of(&|sim| Case { others: an_editor, ..BY_CHANCE }.run(sim), seed);
        let (one, other) = (once(), once());
        let differing = one.lines().zip(other.lines()).skip(2).find(|(a, b)| a != b);
        assert_eq!(differing, None, "with seed {seed}");
    }
}

#[test]
fn undisturbed() {
    BY_CHANCE.tries(1, 300);
}

/// Two windows, with up to 1.5 s each way. Check before Close or another request can wake a stalled save.
#[test]
fn walk_away() {
    use Deed::*;
    const OPEN: Case = Case { walk_away: true, rest: Duration::ZERO, ..USUAL };
    for script in [
        &[(0, Cuts, 2)][..],
        &[(0, Cuts, 2), (1, Pastes, 0)],
        &[(0, Indents, 2)],
        &[(0, Indents, 2), (0, Undoes, 0)],
        &[(0, Writes, 0), (1, Writes, 2)],
    ] {
        Case { script, ..OPEN }.tries(10, 40);
    }
    let head = "---\na: s5z\nb: s6z\n---\n\n";
    Case { head, script: &[(0, Cuts, 3), (0, Pastes, 1)], ..OPEN }.tries(10, 40);
}

#[test]
fn walk_away_with_lost_submissions() {
    Case { walk_away: true, rest: Duration::ZERO, losses: 2, ..BY_CHANCE }.tries(1, 100);
}

#[test]
fn walk_away_beside_an_editor() {
    // The editor sleeps at most 12 s. Allow for a file that shrank (D9), too.
    Case { walk_away: true, others: an_editor, losses: 2, ..BY_CHANCE }.tries(1, 150);
}

#[test]
fn a_word_before_another_when_an_editor_appends() {
    let case = Case { walk_away: true, others: an_editor, losses: 2, ..BY_CHANCE };
    let picks: Vec<u32> = serde_json::from_str(include_str!("walk_away.picks")).unwrap();
    if let Some(failure) = sim_world::replay(&|sim| case.run(sim), &picks) {
        panic!("{failure}");
    }
}

/// Whole pages that come for a view he has left are dropped unread, so no letter may hang on one.
#[test]
fn away_from_a_page_and_back() {
    use Deed::*;
    for script in [
        &[(0, GoesAway, 0), (0, ComesBack, 0), (0, Writes, 0)][..],
        &[(0, Writes, 0), (0, GoesAway, 0), (0, ComesBack, 0), (0, Writes, 0)],
        &[
            (0, Writes, 0),
            (0, GoesAway, 0),
            (1, Writes, 0),
            (0, ComesBack, 0),
            (0, GoesAway, 0),
            (0, ComesBack, 0),
            (0, Enters, 1),
        ],
        &[
            (0, GoesAway, 3),
            (0, ComesBack, 0),
            (0, GoesAway, 0),
            (1, ToTheOtherPage, 0),
            (0, ComesBack, 0),
            (0, Writes, 1),
        ],
    ] {
        Case { script, ..USUAL }.tries(10, 60);
        Case { script, others: an_editor, losses: 2, by_chance: 3, ..USUAL }.tries(1, 60);
    }
}

/// One hand splits a row, and the other takes the row away, before it has heard of it.
#[test]
fn a_new_row_behind_one_that_goes_away() {
    use Deed::*;
    Case { script: &[(0, Enters, 2), (1, ToTheOtherPage, 2)], ..USUAL }.try_all();
}

/// The Undo takes the letters behind which the next word is being typed.
#[test]
fn typing_on_while_an_undo_is_under_way() {
    use Deed::*;
    Case { script: &[(0, Writes, 0), (0, Undoes, 0), (0, Writes, 0)], ..USUAL }.try_all();
}

/// What was deleted, erased or written comes back or goes by Undo; another program writes into that very row; then Redo, or
/// one more Undo. Its words stay (S102, S117).
#[test]
fn another_program_writes_into_what_is_done_again() {
    use Deed::*;
    let others = |sim: &mut Sim, words: Words| {
        sim.program("editor", move |env| {
            if env.life() == 0 {
                env.sleep(Duration::from_millis([5000, 3000, 7000, 1500][env.choose(4)]));
                let word = words.new_one('e');
                words.edit(env, &file_of("a"), |old| old.replace("s2z", &format!("s2z {word}")));
            }
        })
    };
    for deed in [Deletes, Erases, Writes, DeletesPage, ToTheOtherPage] {
        for back in [&[Undoes, Waits, Redoes, Redoes][..], &[Undoes, Redoes, Waits, Undoes], &[Waits, Undoes, Redoes]] {
            let script: Vec<_> = [deed].iter().chain(back).map(|deed| (0, *deed, 1)).collect();
            Case { script: script.leak(), others, ..USUAL }.tries(40, 40);
        }
    }
}

/// The button of a notice takes back one of the last steps, whatever was done since, here and by others; and Undo held to a page.
#[test]
fn a_step_is_taken_back_though_more_was_done_since() {
    use Deed::*;
    for deed in [Deletes, Erases, DeletesPage, ToTheOtherPage, MergesPage] {
        for since in [
            [(0, Writes, 0), (0, TakesBack, 0)],
            [(1, Writes, 1), (0, TakesBack, 0)],
            [(0, Writes, 0), (0, UndoesHere, 0)],
        ] {
            let script: Vec<_> = [(0, deed, 1)].into_iter().chain(since).chain([(0, RedoesHere, 0)]).collect();
            Case { script: script.leak(), others: an_editor, ..USUAL }.tries(40, 40);
        }
    }
}

/// What was cut stands on the other page by now; the notice's Undo waits for that, and then for nothing.
#[test]
fn a_cut_is_taken_back_though_it_was_pasted() {
    use Deed::*;
    for since in
        [[(0, TakesBack, 0), (0, Undoes, 0)], [(0, TakesBack, 0), (1, Undoes, 0)], [(1, Writes, 1), (0, TakesBack, 0)]]
    {
        let script = [(0, Cuts, 0), (0, Pastes, 1)].into_iter().chain(since).chain([(0, TakesBack, 0), (0, Undoes, 0)]);
        Case { script: script.collect::<Vec<_>>().leak(), ..USUAL }.tries(40, 40);
    }
}

/// The other window joins the row, or has moved it, while words are typed in it.
#[test]
fn a_row_that_is_joined_and_moved_away() {
    use Deed::*;
    Case { script: &[(0, Joins, 1), (1, ToTheOtherPage, 0), (1, Writes, 2), (0, Writes, 0)], ..USUAL }.try_all();
}
#[test]
fn a_row_that_is_moved_away() {
    use Deed::*;
    Case { script: &[(1, ToTheOtherPage, 0), (0, Writes, 0), (1, Writes, 1)], ..USUAL }.try_all();
}

/// The words of a row are erased and the row is folded, while somebody writes in it, and folds it too.
#[test]
fn a_row_that_is_erased_and_folded() {
    use Deed::*;
    Case { script: &[(1, Erases, 0), (1, Folds, 0), (0, Writes, 0), (0, Folds, 0)], ..USUAL }.try_all();
}

/// `DONE` without a word behind it, joined to the row above.
#[test]
fn an_empty_task_is_joined() {
    use Deed::*;
    Case { script: &[(0, Erases, 2), (0, Ticks, 2), (0, Joins, 2)], ..USUAL }.first(1);
}

/// The word is typed while the file still says what it said before; then another program appends a line to that.
#[test]
fn a_line_is_appended_while_a_word_waits() {
    use Deed::*;
    let others = |sim: &mut Sim, words: Words| {
        sim.program("editor", move |env| {
            env.sleep(Duration::from_millis(2500));
            words.edit(env, &file_of("a"), |old| format!("{old}- {}\n", words.new_one('e')));
        })
    };
    let script = &[(0, Joins, 1), (0, WritesBefore, 0), (0, Writes, 0)];
    Case { script, others, ..USUAL }.try_all();
}

/// One hand writes a word at the end of a row, the other one at its beginning.
#[test]
fn two_words_in_one_row() {
    use Deed::*;
    Case { script: &[(0, Writes, 0), (1, WritesBefore, 0)], ..USUAL }.try_all();
    Case { script: &[(0, WritesBefore, 0), (1, WritesBefore, 0)], ..USUAL }.try_all();
}

#[test]
fn wishes_are_lost() {
    Case { losses: 4, ..BY_CHANCE }.tries(1, 300);
}

#[test]
fn three_windows() {
    Case { windows: 3, by_chance: 9, ..USUAL }.tries(1, 200);
}

/// One hand deletes the page on which the other one writes, or moves a row there, or takes back something.
#[test]
fn a_page_is_deleted_while_it_is_written_on() {
    use Deed::*;
    for other in [Writes, ToTheOtherPage, Undoes, DeletesPage] {
        Case { script: Box::leak(Box::new([(0, DeletesPage, 0), (1, other, 1)])), ..USUAL }.tries(100, 100);
        Case { script: Box::leak(Box::new([(1, other, 1), (0, DeletesPage, 0), (0, Undoes, 0)])), ..USUAL }
            .tries(100, 100);
    }
}

/// Another program writes into the file between the deletion and its way to the trash, or just after.
#[test]
fn a_page_is_deleted_while_another_program_writes_there() {
    use Deed::*;
    Case { script: &[(0, DeletesPage, 0)], others: writes_twice, ..USUAL }.tries(300, 300);
    Case { script: &[(0, DeletesPage, 0), (1, Writes, 0)], others: writes_twice, ..USUAL }.tries(300, 300);
}

/// Another program has taken away a line of its own, which is not believed at once (D9). Meanwhile a block goes to the other
/// page, and the page it was on is deleted.
#[test]
fn a_page_is_deleted_while_a_shorter_file_is_not_believed() {
    use Deed::*;
    let others = |sim: &mut Sim, words: Words| {
        sim.program("editor", move |env| {
            let own = format!("- {}\n", words.new_one('e'));
            words.edit(env, &file_of("a"), |old| format!("{old}{own}"));
            env.sleep(Duration::from_millis([2000, 3000, 1200, 4000][env.choose(4)]));
            words.is_gone(env, &own);
            words.edit(env, &file_of("a"), |old| old.replace(&own, ""));
        })
    };
    Case { script: &[(0, ToTheOtherPage, 0), (1, DeletesPage, 2)], others, ..USUAL }.try_all();
}

fn writes_twice(sim: &mut Sim, words: Words) {
    sim.program("editor", move |env| {
        for wait in if env.life() == 0 { &[1000, 0][..] } else { &[] } {
            env.sleep(Duration::from_millis(wait + 100 * env.choose(40) as u64));
            words.edit(env, &file_of("a"), |old| format!("{old}- {}\n", words.new_one('e')));
        }
    });
}

/// It deletes a page that is long saved, or was just written on: what stood there is among the kept texts.
#[test]
fn another_program_deletes_a_page() {
    use Deed::*;
    let others = |sim: &mut Sim, words: Words| {
        sim.program("editor", move |env| {
            if env.life() == 0 {
                env.sleep(Duration::from_millis([4000, 300, 1200, 9000][env.choose(4)]));
                words.deletes(env, &file_of("a"));
            }
        })
    };
    for script in [&[][..], &[(0, Writes, 0)], &[(0, Writes, 0), (1, ToTheOtherPage, 1)]] {
        Case { script, others, ..USUAL }.tries(150, 150);
    }
    // somebody goes on there
    Case { script: &[(0, Writes, 0), (0, Writes, 0), (0, Writes, 0), (1, Enters, 0)], others, ..USUAL }.tries(150, 150);
    Case { others, ..BY_CHANCE }.tries(1, 200);
}

/// And Tine dies at any moment round that, and starts again. (Of a page on which nobody has written here it knows nothing
/// then.)
#[test]
fn another_program_deletes_a_page_and_tine_dies() {
    use Deed::*;
    let others = |sim: &mut Sim, words: Words| {
        sim.program("editor", move |env| {
            let path = file_of("a");
            let before = env.text(&path);
            for _ in 0..if env.life() == 0 { 100 } else { 0 } {
                env.sleep(Duration::from_millis(50));
                if env.text(&path) != before {
                    env.sleep(Duration::from_millis([0, 100, 3000, 9000][env.choose(4)]));
                    return words.deletes(env, &path);
                }
            }
        })
    };
    for limits in [Limits { kills: 1, ..NOTHING }, Limits { power_losses: 1, ..NOTHING }] {
        for script in [&[(0, Writes, 0)][..], &[(0, Writes, 0), (1, ToTheOtherPage, 1)]] {
            Case { script, others, limits, ..USUAL }.tries(300, 300);
        }
    }
}

/// The page gets another name and file while somebody writes on it, moves a row, takes back something.
#[test]
fn a_page_is_renamed_while_it_is_written_on() {
    use Deed::*;
    for other in [Writes, ToTheOtherPage, Undoes, RenamesPage, DeletesPage] {
        Case { script: Box::leak(Box::new([(0, RenamesPage, 0), (1, other, 1)])), links: true, ..USUAL }
            .tries(100, 100);
        Case {
            script: Box::leak(Box::new([(1, other, 1), (0, RenamesPage, 0), (0, Undoes, 0)])),
            links: true,
            ..USUAL
        }
        .tries(100, 100);
    }
}

#[test]
fn a_page_is_renamed_while_another_program_writes_there() {
    for name in ["a", "b", "c"] {
        let others = match name {
            "a" => |sim: &mut Sim, words: Words| appends(sim, words, "a"),
            "b" => |sim: &mut Sim, words: Words| appends(sim, words, "b"),
            _ => |sim: &mut Sim, words: Words| appends(sim, words, "c"),
        };
        Case { script: &[(0, Deed::RenamesPage, 0)], links: true, others, ..USUAL }.tries(300, 300);
        // what was typed just before goes into the old file first, or no more
        let script = &[(0, Deed::Writes, 0), (0, Deed::RenamesPage, 0)];
        Case { script, links: true, others, ..USUAL }.tries(300, 300);
    }
}

/// The power goes, or the program is killed, at any moment of a rename that also changes the other file.
#[test]
fn a_rename_is_cut_off() {
    let power = Limits { power_losses: 1, ..NOTHING };
    let kills = Limits { kills: 2, ..NOTHING };
    for limits in [power, kills] {
        let case = Case { script: &[(0, Deed::RenamesPage, 0)], links: true, limits, ..USUAL };
        case.tries(400, 200);
        let others = |sim: &mut Sim, words: Words| appends(sim, words, "a");
        Case { others, ..case }.tries(200, 400);
    }
}

/// One page goes into the other while somebody writes on either, in a window or by another program, and the power goes.
#[test]
fn a_page_goes_into_another() {
    use Deed::*;
    for other in [Writes, ToTheOtherPage, Undoes, RenamesPage, DeletesPage] {
        let script = Box::leak(Box::new([(0, MergesPage, 0), (1, other, 1)]));
        Case { script, links: true, ..USUAL }.tries(100, 100);
        let script = Box::leak(Box::new([(1, other, 1), (0, MergesPage, 0), (0, Undoes, 0)]));
        Case { script, links: true, ..USUAL }.tries(100, 100);
    }
    let script = &[(0, Writes, 0), (0, MergesPage, 0)];
    let all: [fn(&mut Sim, Words); 2] = [|sim, words| appends(sim, words, "a"), |sim, words| appends(sim, words, "b")];
    for others in all {
        Case { script, links: true, others, ..USUAL }.tries(300, 300);
        for limits in [Limits { power_losses: 1, ..NOTHING }, Limits { kills: 2, ..NOTHING }] {
            Case { script, links: true, limits, others, ..USUAL }.tries(200, 300);
        }
    }
}

/// A backup is restored while the other window writes, and another program, and the power goes: what was safe is in a page,
/// in the trash, among the kept texts or in a backup.
#[test]
fn a_backup_is_restored() {
    use Deed::*;
    for other in [Writes, ToTheOtherPage, Undoes, RenamesPage, DeletesPage] {
        let script = Box::leak(Box::new([(1, Writes, 1), (0, Restores, 0), (1, other, 1), (0, Undoes, 0)]));
        Case { script, ..USUAL }.tries(100, 100);
    }
    let script = &[(1, Writes, 1), (0, Restores, 0)];
    let others = |sim: &mut Sim, words: Words| appends(sim, words, "a");
    Case { script, others, ..USUAL }.tries(300, 300);
    for limits in [Limits { power_losses: 1, ..NOTHING }, Limits { kills: 2, ..NOTHING }] {
        Case { script, limits, ..USUAL }.tries(300, 200);
        Case { script, limits, others, ..USUAL }.tries(100, 300);
    }
    // a line goes on which one has just written, so that the letters are older than the wish and in no file
    let script = &[(1, Writes, 3), (0, Restores, 0)];
    Case { script, others: takes_back, ..USUAL }.tries(300, 300);
}

/// The page gets another name before the backup is restored, and all is taken back at once: the second Undo wakes what the
/// page said and deletes the file that the restoring brought, which has its name.
#[test]
fn a_backup_is_restored_after_a_rename_and_both_are_taken_back() {
    use Deed::*;
    let script = &[(1, Restores, 0), (1, Restores, 0), (0, RenamesPage, 3), (0, Undoes, 0), (0, Undoes, 0)];
    Case { script, ..USUAL }.tries(100, 300);
}

fn takes_back(sim: &mut Sim, words: Words) {
    sim.program("editor", move |env| {
        if env.life() == 0 {
            let own = format!("- {}\n", words.new_one('e'));
            words.edit(env, &file_of("a"), |old| format!("{old}{own}"));
            env.sleep(Duration::from_millis(500 + 250 * env.choose(20) as u64));
            words.is_gone(env, &own);
            words.edit(env, &file_of("a"), |old| old.replace(&own, ""));
        }
    });
}

fn appends(sim: &mut Sim, words: Words, page: &'static str) {
    sim.program("editor", move |env| {
        if env.life() == 0 {
            env.sleep(Duration::from_millis(1000 + 100 * env.choose(40) as u64));
            words.edit(env, &file_of(page), |old| format!("{old}- {}\n", words.new_one('e')));
        }
    });
}

#[test]
fn a_backup_before_each_act_over_files() {
    Case { many: 2, others: an_editor, ..BY_CHANCE }.tries(1, 300);
}

/// One window shows only the first page, one only the other, and the third both (N7).
const APART: Case = Case { windows: 3, shown: &[&["a"], &["b"]], ..USUAL };

/// The hand goes on writing where the block stood; its letters belong to a page that its window does not show.
#[test]
fn a_row_goes_to_a_page_that_its_writer_does_not_show() {
    use Deed::*;
    Case { script: &[(0, Writes, 2), (2, ToTheOtherPage, 2)], ..APART }.try_all();
}

#[test]
fn windows_that_show_different_pages() {
    Case { by_chance: 9, ..APART }.tries(1, 300);
}

/// Every deed in every row of one window, and the same of the other one before either has heard of it.
mod pairs {
    use super::*;

    fn part(part: usize, parts: usize) {
        let all = || Deed::ALL[1..].iter().flat_map(|deed| (0..5).map(move |row| (*deed, row)));
        for (i, (one, first)) in all().enumerate() {
            for (other, second) in all().skip((part + i) % parts).step_by(parts) {
                let case = Case { script: Box::leak(Box::new([(0, one, first), (1, other, second)])), ..USUAL };
                case.first(1);
            }
        }
    }
    #[test]
    fn a_quarter() {
        part(0, 4);
    }
    #[test]
    fn another_quarter() {
        part(1, 4);
    }
    #[test]
    fn a_third_one() {
        part(2, 4);
    }
    #[test]
    fn the_last_one() {
        part(3, 4);
    }
}

/// Another program appends lines, and changes the first one.
fn an_editor(sim: &mut Sim, words: Words) {
    let program = move |env: &Env| {
        // A program that is killed comes back an hour later, when Tine has closed.
        for _ in 0..if env.life() == 0 { 3 } else { 0 } {
            env.sleep(Duration::from_millis([300, 900, 2500, 4000][env.choose(4)]));
            let (page, word) = (PAGES[env.choose(2)], words.new_one('e'));
            match env.choose(3) {
                0 => words.edit(env, &file_of(page), |old| format!("{old}- {word}\n")),
                1 => words.edit(env, &file_of(page), |old| format!("- {word}\n{old}")),
                _ => words.edit(env, &file_of(page), |old| match old.split_once('\n') {
                    Some((first, rest)) => format!("{first} {word}\n{rest}"),
                    None => format!("- {word}\n"),
                }),
            }
        }
    };
    sim.program("editor", program);
}

#[test]
fn beside_an_editor() {
    Case { others: an_editor, ..BY_CHANCE }.tries(1, 300);
}

/// It reads the page, waits or not, and saves the whole of it changed, without looking again; and now and then an old copy.
/// It takes away only words of its own. Either it writes into lines or it moves them: a line of one word that has moved and
/// has a second word is no longer the same one (T7).
fn one_that_rewrites(sim: &mut Sim, words: Words) {
    let program = move |env: &Env| {
        let path = file_of(PAGES[0]);
        let mut copies: Vec<String> = vec![];
        let moves = env.choose(2) == 1;
        for _ in 0..if env.life() == 0 { 5 } else { 0 } {
            env.sleep(Duration::from_millis([1200, 0, 20, 200][env.choose(4)]));
            let text = env.text(&path).unwrap_or_default();
            copies.push(text.clone());
            let mut lines: Vec<String> = text.lines().map(String::from).collect();
            let i = env.choose(lines.len().max(1));
            match env.choose(if lines.len() < 2 { 2 } else { 6 }) {
                0 => lines.push(format!("- {}", words.new_one('e'))),
                1 => lines.insert(i, format!("- {}", words.new_one('e'))),
                2 if !moves => lines[i] = lines[i].replacen("- ", &format!("- {} ", words.new_one('e')), 1),
                2 | 3 if moves => lines.swap(i, i.saturating_sub(1)),
                3 => continue,
                4 if words_of(&lines[i]).iter().all(|w| w.starts_with('e')) => words.is_gone(env, &lines.remove(i)),
                4 => continue,
                _ => {
                    let old = &copies[copies.len().saturating_sub(1 + env.choose(4))];
                    let own = words_of(&text).into_iter().filter(|w| w.starts_with('e'));
                    own.filter(|w| !words_of(old).contains(w)).for_each(|w| words.is_gone(env, &w));
                    lines = old.lines().map(String::from).collect();
                }
            }
            env.sleep(Duration::from_millis([0, 1, 100][env.choose(3)]));
            words.saves(env, &path, &lines.iter().map(|l| format!("{l}\n")).collect::<String>());
        }
    };
    sim.program("editor", program);
}

#[test]
fn commands_and_one_that_rewrites() {
    Case { windows: 0, adds: 5, others: one_that_rewrites, ..USUAL }.tries(1, 300);
}

/// It adds lines, and takes away again those that still say nothing but its own words: a cursor may stand in them (W5). A
/// new line soon after that comes in the place of the old one, for the shorter text was not believed yet (D9).
fn one_that_takes_back(sim: &mut Sim, words: Words) {
    let program = move |env: &Env| {
        let is_own = |line: &str| {
            let said = words_of(line);
            !said.is_empty() && said.iter().all(|w| w.starts_with('e')) && line.trim_start().starts_with("- e")
        };
        for _ in 0..if env.life() == 0 { 6 } else { 0 } {
            env.sleep(Duration::from_millis([1200, 300, 2500, 4000][env.choose(4)]));
            let path = file_of(PAGES[env.choose(2)]);
            if env.choose(2) == 0 {
                words.edit(env, &path, |old| format!("{old}- {}\n", words.new_one('e')));
                continue;
            }
            let text = env.text(&path).unwrap_or_default();
            let Some(own) = text.lines().find(|l| is_own(l)) else { continue };
            words.is_gone(env, own);
            words.edit(env, &path, |old| old.lines().filter(|l| *l != own).map(|l| format!("{l}\n")).collect());
        }
    };
    sim.program("editor", program);
}

#[test]
fn windows_and_one_that_takes_back() {
    Case { others: one_that_takes_back, ..BY_CHANCE }.tries(1, 300);
}

/// Another program takes away a line of its own while a cursor stands in it, and the other window writes elsewhere (W5).
#[test]
fn a_line_is_taken_away_under_the_cursor() {
    use Deed::*;
    let others = |sim: &mut Sim, words: Words| {
        sim.program("editor", move |env| {
            let own = format!("- {}\n", words.new_one('e'));
            words.edit(env, &file_of("a"), |old| format!("{old}{own}"));
            env.sleep(Duration::from_millis([6000, 3500, 4500, 12_000][env.choose(4)]));
            words.is_gone(env, &own);
            words.edit(env, &file_of("a"), |old| old.replace(&own, ""));
        })
    };
    Case { script: &[(0, Goes, 3), (1, Writes, 1)], others, ..USUAL }.try_all();
}

/// It never takes in a word of ours, and never writes the same text twice, as long as somebody changes what it wrote.
fn one_that_never_has_our_words(sim: &mut Sim, words: Words) {
    let program = move |env: &Env| {
        let path = file_of(PAGES[0]);
        let mut last = String::new();
        for _ in 0..if env.life() == 0 { 20 } else { 0 } {
            let word = words.new_one('e');
            words.is_gone(env, &words_of(&last).pop().unwrap_or_default());
            last = format!("- s1z\n\t- s2z\n- s3z\n- {word}\n");
            words.saves(env, &path, &last);
            let since = env.elapsed();
            while env.text(&path).as_ref() == Some(&last) {
                if env.elapsed() > since + Duration::from_secs(40) {
                    return;
                }
                env.sleep(Duration::from_millis([500, 100, 2000][env.choose(3)]));
            }
        }
        panic!("the page does not come to rest");
    };
    sim.program("stubborn", program);
}

/// D13.
#[test]
fn a_page_comes_to_rest() {
    let rest = Duration::from_secs(120);
    Case { windows: 0, adds: 3, rest, others: one_that_never_has_our_words, ..USUAL }.tries(1, 200);
}

mod disasters {
    use super::*;

    const KILLS: Limits = Limits { kills: 2, ..NOTHING };

    #[test]
    fn killed() {
        Case { limits: KILLS, ..BY_CHANCE }.tries(1, 300);
    }

    #[test]
    fn killed_beside_an_editor() {
        Case { limits: KILLS, others: an_editor, losses: 2, ..BY_CHANCE }.tries(1, 300);
    }

    #[test]
    fn killed_while_a_page_is_deleted() {
        use Deed::*;
        let script = &[(0, Writes, 0), (0, DeletesPage, 0), (1, ToTheOtherPage, 0), (0, Undoes, 0)];
        Case { limits: Limits { kills: 1, ..NOTHING }, many: 2, script, ..USUAL }.tries(400, 300);
    }

    /// Of the old file and a new one of the same name, the first comes out of the trash.
    #[test]
    fn killed_while_a_page_is_deleted_beside_an_editor() {
        let limits = Limits { kills: 1, ..NOTHING };
        let script = &[(0, Deed::DeletesPage, 0)];
        Case { limits, script, others: writes_twice, ..USUAL }.tries(400, 600);
        Case { limits, script, others: writes_twice, drive: Settings::exfat, ..USUAL }.tries(400, 600);
    }

    #[test]
    fn power_lost() {
        Case { limits: Limits { power_losses: 2, ..NOTHING }, ..BY_CHANCE }.tries(1, 300);
    }

    #[test]
    fn refused() {
        Case { limits: Limits { faults: 2, ..NOTHING }, ..BY_CHANCE }.tries(1, 300);
    }

    #[test]
    fn everything_on_a_drive_without_swap() {
        let limits = Limits { kills: 1, faults: 1, ..NOTHING };
        Case { drive: Settings::exfat, limits, others: an_editor, losses: 2, ..BY_CHANCE }.tries(1, 300);
    }

    /// Of a drive where locks have no effect: the second one takes over, and the first one learns of it (D1).
    #[test]
    fn a_second_tine() {
        let home = || Settings { locks: Locks::NoEffect, ..Settings::ext4() };
        Case { home, second: true, ..BY_CHANCE }.tries(1, 300);
    }

    #[test]
    fn a_second_tine_that_has_to_wait() {
        Case { second: true, ..BY_CHANCE }.tries(1, 100);
    }
}

/// How long versions are remembered (D11) decides where a text comes to stand, and never whether it is still there: none, as
/// long as now, or an hour. What went off the page then stands in the history.
mod any_time {
    use super::*;

    const DRAWN: &[Duration] = &[Duration::ZERO, Duration::from_secs(600), Duration::from_secs(3600)];
    const NONE: &[Duration] = &[Duration::ZERO, Duration::ZERO];
    const ANY: Case = Case { young: DRAWN, ..BY_CHANCE };

    /// It writes back what it read long before.
    fn one_with_an_old_copy(sim: &mut Sim, words: Words) {
        sim.other("editor", move |env| {
            for _ in 0..3 {
                let path = file_of(PAGES[env.choose(2)]);
                let copy = env.text(&path).unwrap_or_default();
                env.sleep(Duration::from_millis([900, 2500, 6000][env.choose(3)]));
                words.saves(env, &path, &format!("{copy}- {}\n", words.new_one('e')));
            }
        });
    }

    #[test]
    fn without_the_history_a_text_is_gone() {
        let case = Case { young: NONE, has_history: false, others: one_with_an_old_copy, ..BY_CHANCE };
        let failure = sim_world::by_chance(&|sim| case.run(sim), 0..300).expect("this is what it is for");
        assert!(failure.why.starts_with("lost: "), "{failure}");
        Case { has_history: true, ..case }.tries(1, 300);
    }

    #[test]
    fn beside_others() {
        for others in [an_editor, one_with_an_old_copy, one_that_takes_back] {
            Case { others, ..ANY }.tries(1, 300);
        }
        Case { windows: 0, by_chance: 0, adds: 5, others: one_that_rewrites, ..ANY }.tries(1, 300);
    }

    #[test]
    fn in_a_disaster() {
        for others in [an_editor, one_with_an_old_copy] {
            Case { limits: Limits { kills: 2, ..NOTHING }, others, losses: 2, ..ANY }.tries(1, 300);
            Case { limits: Limits { faults: 2, kills: 1, ..NOTHING }, others, ..ANY }.tries(1, 300);
        }
        Case { limits: Limits { power_losses: 2, ..NOTHING }, ..ANY }.tries(1, 300);
        Case { limits: Limits { kills: 1, faults: 1, ..NOTHING }, drive: Settings::exfat, others: an_editor, ..ANY }
            .tries(1, 300);
    }

    #[test]
    fn a_page_is_deleted() {
        use Deed::*;
        let limits = Limits { kills: 1, ..NOTHING };
        Case { script: &[(0, DeletesPage, 0), (1, Writes, 0)], others: writes_twice, limits, young: DRAWN, ..USUAL }
            .tries(300, 300);
    }
}

/// The drive of Tine's own folder is full for a while, once or twice; the graph's is not. The log still takes short entries
/// then, and no long ones.
fn fills_the_other_drive(sim: &mut Sim, words: Words) {
    words.log_refuses();
    sim.other("filler", |env| {
        for _ in 0..1 + env.choose(2) {
            env.sleep(Duration::from_millis(500 * (1 + env.choose(8)) as u64));
            let space = [0, 300, 3000][env.choose(3)];
            env.set("/", |drive| drive.space = Some(space));
            env.sleep(Duration::from_secs([8, 1, 3, 40][env.choose(4)]));
            env.set("/", |drive| drive.space = None);
        }
    });
}

#[test]
fn the_log_refuses_long_entries() {
    let sizes = Sizes { log: 2048, ..USUAL.sizes };
    let case = Case { others: fills_the_other_drive, sizes, rest: Duration::from_secs(100), ..BY_CHANCE };
    case.tries(40, 200);
    let with_an_editor = |sim: &mut Sim, words: Words| {
        fills_the_other_drive(sim, words.clone());
        one_that_rewrites(sim, words);
    };
    Case { others: with_an_editor, ..case }.tries(1, 150);
    Case { limits: Limits { kills: 1, ..NOTHING }, ..case }.tries(1, 150);
}

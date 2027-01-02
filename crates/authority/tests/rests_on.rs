//! What an act over several files rests on is on the drive before the act is in the log (14, M5), also what another program
//! wrote and never flushed: whenever the power fails, what the act has moved stands somewhere, and not by half.
use authority::{Delete, Message, Move, Place, RenamePage, Seen, What};
use sim_world::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const A: &str = "/graph/pages/a.md";
const B: &str = "/graph/pages/b.md";
const C: &str = "/graph/pages/c.md";
const CONFIG: &str = "/graph/logseq/config.edn";

/// The last block of one page to the end of another.
fn moves(tine: &Tine, from: &str, to: &str) -> What {
    let (from, to) = (page(tine, from), page(tine, to));
    let place = Place { page: to.id, under: None, after: to.blocks().last().map(|b| b.id) };
    What::Move(Move { page: from.id, blocks: vec![from.blocks().last().unwrap().id], to: place })
}

/// `first`: the first life up to its act, which counts from its answer on. `is_whole`: what the files have to hold then,
/// after a loss of power at any moment and another life.
fn whenever_the_power_fails(
    files: &'static [(&str, &str)],
    first: fn(&Env) -> (Tine, bool),
    is_whole: fn(&Env) -> bool,
) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.mount("/home", Settings::ext4()).map_err(|e| e.to_string())?;
        files.iter().for_each(|(path, text)| env.edit_for_good(path, |_| (*text).to_owned()));
        let is_done = Rc::new(Cell::new(false));
        let done = is_done.clone();
        sim.limits = Limits { power_losses: 1, in_turn: true, steps: 60_000, ..Limits::default() };
        sim.program("tine", move |env| {
            env.set("/graph", |s| s.flush_takes = Duration::ZERO);
            let mut tine = if env.life() == 0 {
                let (tine, was_done) = first(env);
                done.set(was_done);
                tine
            } else {
                let Some(mut tine) = Tine::open(env) else { return };
                tine.until(|t| !t.authority.snapshot().reading);
                tine
            };
            passes(&mut tine, Duration::from_secs(1));
            env.set("/graph", |s| s.flush_takes = Duration::ZERO);
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
        });
        sim.run()?;
        if !is_done.get() || is_whole(&env) {
            return Ok(());
        }
        let left: Vec<_> = [A, B, C, CONFIG].iter().filter_map(|f| Some((*f, env.text(f)?))).collect();
        Err(format!("done, and yet {left:?}"))
    };
    let searched = every(&run, 2, 6000);
    println!("{} runs, all: {}", searched.runs, searched.complete);
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

fn opens(env: &Env) -> (Tine, Row) {
    let mut tine = Tine::open(env).unwrap();
    tine.until(|t| !t.authority.snapshot().reading);
    let row = Row::of(&mut tine);
    (tine, row)
}
fn does(tine: &mut Tine, row: &mut Row, what: What) -> bool {
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
    row.answers(tine, wish).last().is_some_and(|a| a == "done")
}
fn stands(env: &Env, block: &str) -> bool {
    [A, B, C].iter().filter_map(|f| env.text(f)).any(|text| text.lines().any(|l| l == block))
}

/// The run that found it there is over: the next one can't know whether it was flushed.
#[test]
fn onto_a_page_that_another_program_made_before_the_last_start() {
    whenever_the_power_fails(
        &[(A, "- one\n- two\n"), (C, "- c\n")],
        |env| {
            env.put(B, "- three\n");
            let (mut tine, mut row) = opens(env);
            for page in ["b", "c"] {
                let what = types(&tine, page, " now");
                row.wishes(&mut tine, what);
            }
            passes(&mut tine, Duration::from_millis(50));
            tine.until(|t| t.authority.at_the_end().is_logged);
            drop(tine); // as if it had been killed: the files wait for the next
            env.sleep(Duration::from_secs(1)); // its threads end
            assert_eq!(env.text(B).unwrap(), "- three\n");
            env.set("/graph", |s| s.flush_takes = Duration::from_secs(10));
            let (mut tine, mut row) = opens(env);
            let what = moves(&tine, "a", "b");
            let is_done = does(&mut tine, &mut row, what);
            (tine, is_done)
        },
        |env| stands(env, "- two"),
    );
}

/// The page to which something is moved says afterwards what its file said before, so nothing is owed to it.
#[test]
fn onto_a_page_whose_file_need_not_change() {
    whenever_the_power_fails(
        &[(A, "- one\n- z\n"), (B, "- three\n")],
        |env| {
            env.put(B, "- three\n- zx\n");
            let (mut tine, mut row) = opens(env);
            let b = page(&tine, "b");
            let last = b.blocks().last().unwrap();
            let blocks = vec![Seen { block: last.id, print: page::print_of(last, page::Kind::Markdown) }];
            row.wishes(&mut tine, What::Delete(Delete { page: b.id, blocks, unseen: false }));
            let what = types(&tine, "a", "x");
            row.wishes(&mut tine, what);
            let what = moves(&tine, "a", "b");
            let is_done = does(&mut tine, &mut row, what);
            (tine, is_done)
        },
        |env| stands(env, "- zx"),
    );
}

/// Else the older settings come back, and count as another program's word against the new name.
#[test]
fn a_rename_and_the_favorites_that_go_along() {
    whenever_the_power_fails(
        &[(A, "- one\n"), (C, "- of [[a]]\n"), (CONFIG, "{:favorites [\"a\"]}\n")],
        |env| {
            let (mut tine, mut row) = opens(env);
            env.put(CONFIG, "{:favorites [\"a\" \"c\"]}\n");
            tine.until(|t| t.authority.snapshot().settings.favorites.len() == 2);
            let (page, name) = (page(&tine, "a").id, "Job".into());
            let what = RenamePage { page, name, is_sure: false, into: vec![], takes_alias: false, had: None };
            let is_done = does(&mut tine, &mut row, What::RenamePage(what));
            (tine, is_done)
        },
        |env| env.text(CONFIG).is_some_and(|text| text.contains("\"Job\"")),
    );
}

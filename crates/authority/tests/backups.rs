//! Backups that nobody asks for (chapter 12), over the real store in the simulated world. That nobody waits for one is
//! tried in the real app (tests/app/thread/test_backup.py): here one thread goes on until it has to wait.
use authority::{Message, News, Told};
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use world::Tine;

mod world;

const A: &str = "/graph/pages/a.md";
const HOUR: Duration = Duration::from_secs(3600);

fn zips(env: &Env) -> Vec<String> {
    env.files("/home/drawers/backups").into_iter().filter(|f| f.ends_with(".zip")).collect()
}

fn closes(tine: &mut Tine) {
    tine.takes(Message::Close { patience: Duration::from_secs(3600) });
    tine.until(|t| t.closed.is_some());
}

/// Time in which nobody watches closely.
fn passes(tine: &mut Tine, time: Duration) {
    let end = tine.env.elapsed() + time;
    while tine.env.elapsed() < end {
        let now = tine.env.elapsed();
        if let Ok(message) = tine.came.try_recv() {
            tine.takes(message);
        } else if tine.wake.is_some_and(|wake| wake <= now) {
            tine.takes(Message::Tick);
        } else {
            let next = tine.wake.unwrap_or(end).min(end).min(now + time / 200);
            tine.env.sleep(next - now);
        }
    }
}

/// Tine opened and closed so often, in every way that these limits allow.
fn lives(limits: Limits, openings: &'static [fn(&mut Tine)], is_well: fn(&Env) -> Result<(), String>) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put(A, "- one\n- two\n");
        sim.program("tine", move |env| {
            for opening in openings {
                env.sleep(Duration::from_secs(1)); // the last thread of the one before has let the lock go
                let mut tine = Tine::open(env).unwrap();
                opening(&mut tine);
            }
        });
        sim.limits = Limits { steps: 60_000, in_turn: true, ..limits };
        sim.run()?;
        is_well(&env)
    };
    let searched = every(&run, 2, 1500);
    println!("{} runs, {}", searched.runs, if searched.complete { "all there are" } else { "not all" });
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: true, steps: 60_000 };

/// One after the opening, none if nothing has changed, and one a day.
#[test]
fn at_an_opening_and_once_a_day() {
    fn first(tine: &mut Tine) {
        tine.until(|t| zips(&t.env).len() == 1);
        assert!(!tine.authority.snapshot().reading);
        passes(tine, 25 * HOUR);
        assert_eq!(zips(&tine.env).len(), 1, "nothing has changed");
        tine.asks_for("more");
        passes(tine, HOUR);
        assert_eq!(zips(&tine.env).len(), 1, "that was not a day ago");
        passes(tine, 24 * HOUR);
        assert_eq!(zips(&tine.env).len(), 2);
        closes(tine);
    }
    fn second(tine: &mut Tine) {
        passes(tine, HOUR);
        assert_eq!(zips(&tine.env).len(), 2, "nothing has changed since");
        tine.asks_for("again");
        closes(tine);
    }
    fn third(tine: &mut Tine) {
        tine.until(|t| zips(&t.env).len() == 3);
        closes(tine);
    }
    lives(NOTHING, &[first, second, third], |_| Ok(()));
}

/// It is told once, and tried again.
#[test]
fn when_none_can_be_made() {
    fn life(tine: &mut Tine) {
        tine.env.make_folder(Path::new("/home/drawers/backups")).unwrap();
        tine.env.set_allowed("/home/drawers/backups", false, false).unwrap();
        tine.authority.connect();
        let told = |t: &Tine| {
            let news = t.heard.iter().filter_map(|(_, n)| if let News::Accepted(a) = n { Some(&a.told) } else { None });
            news.flatten().filter(|t| matches!(t, Told::NoBackup { of_act: false, .. })).count()
        };
        passes(tine, 5 * HOUR);
        assert_eq!(told(tine), 1);
        tine.env.set_allowed("/home/drawers/backups", true, true).unwrap();
        passes(tine, 2 * HOUR);
        assert_eq!((told(tine), zips(&tine.env).len()), (1, 1));
        closes(tine);
    }
    lives(NOTHING, &[life], |_| Ok(()));
}

/// Killed anywhere, or without power: the next opening makes a whole one, and no half one is left that looks like it.
#[test]
fn a_death_in_the_middle_of_it() {
    fn life(tine: &mut Tine) {
        tine.until(|t| t.page().is_some());
        tine.asks_for("typed");
        passes(tine, Duration::from_secs(20));
        closes(tine);
    }
    let is_well = |env: &Env| {
        let files = env.files("/home/drawers/backups");
        let is_whole = |f: &String| f.ends_with(".zip") && env.stat(Path::new(f)).is_ok_and(|s| s.len > 0);
        let is_well = !files.is_empty() && files.iter().all(is_whole);
        if is_well { Ok(()) } else { Err(format!("there lies {files:?}")) }
    };
    for limits in [Limits { kills: 2, ..NOTHING }, Limits { power_losses: 1, kills: 1, ..NOTHING }] {
        lives(limits, &[life], is_well);
    }
}

//! The user's own styles are saved (chapter 17), over the real store in the simulated world.
use authority::{Message, StylesSaved};
use sim_world::*;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use world::Tine;

mod world;

const CSS: &str = "/graph/logseq/custom.css";
const OLD: &str = "a { }\n";
const MINE: &str = "a { color: red }\n";
const MORE: &str = "a { color: blue }\n";
const HIS: &str = "b { }\n";

fn held(text: &str) -> Option<std::sync::Arc<[u8]>> {
    Some(text.as_bytes().into())
}
fn opens(env: &Env) -> Option<Tine> {
    let mut tine = Tine::open(env)?;
    tine.until(|t| !t.authority.snapshot().reading);
    Some(tine)
}
fn closes(tine: &mut Tine) {
    tine.takes(Message::Close { patience: Duration::from_secs(3600) });
    tine.until(|t| t.closed.is_some());
}
fn answer(tine: &mut Tine, came: &Receiver<StylesSaved>) -> StylesSaved {
    loop {
        if let Ok(answer) = came.try_recv() {
            return answer;
        }
        let end = tine.env.elapsed() + Duration::from_millis(20);
        tine.until(|t| t.env.elapsed() >= end);
    }
}
fn has_files(env: &Env) {
    env.mount("/graph", Settings::ext4()).unwrap();
    env.put("/graph/pages/a.md", "- one\n");
    env.put(CSS, OLD);
}
fn lives(life: impl Fn(&mut Tine) + Clone + 'static) {
    let run = |sim: &mut Sim| {
        has_files(&sim.env());
        let life = life.clone();
        sim.program("tine", move |env| {
            let mut tine = opens(env).unwrap();
            life(&mut tine);
            closes(&mut tine);
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

#[test]
fn one_save_after_the_other() {
    lives(|tine| {
        let first = tine.authority.save_styles(held(OLD), held(MINE));
        let second = tine.authority.save_styles(held(MINE), held(MORE));
        // who began with the old text doesn't know of the first
        let other = tine.authority.save_styles(held(OLD), held(HIS));
        assert_eq!(answer(tine, &other), StylesSaved::Changed(held(MORE)));
        assert_eq!(answer(tine, &first), StylesSaved::Yes);
        assert_eq!(answer(tine, &second), StylesSaved::Yes);
        assert_eq!(tine.env.text(CSS).as_deref(), Some(MORE));
        let gone = tine.authority.save_styles(held(MORE), None);
        assert_eq!(answer(tine, &gone), StylesSaved::Yes);
        assert_eq!(tine.env.text(CSS), None);
        let new = tine.authority.save_styles(None, held(MINE));
        assert_eq!(answer(tine, &new), StylesSaved::Yes);
        assert_eq!(tine.env.text(CSS).as_deref(), Some(MINE));
    });
}

/// What he writes between opening and saving is not written over; then the user chooses his own, and that holds.
#[test]
fn another_program_was_first() {
    lives(|tine| {
        tine.env.put(CSS, HIS);
        let came = tine.authority.save_styles(held(OLD), held(MINE));
        assert_eq!(answer(tine, &came), StylesSaved::Changed(held(HIS)));
        assert_eq!(tine.env.text(CSS).as_deref(), Some(HIS));
        let came = tine.authority.save_styles(held(HIS), held(MINE));
        assert_eq!(answer(tine, &came), StylesSaved::Yes);
        assert_eq!(tine.env.text(CSS).as_deref(), Some(MINE));
    });
}

#[test]
fn what_the_drive_refuses_is_said_and_tried_again() {
    lives(|tine| {
        tine.env.set_allowed("/graph/logseq", true, false).unwrap();
        let came = tine.authority.save_styles(held(OLD), held(MINE));
        assert!(matches!(answer(tine, &came), StylesSaved::Waits(_)));
        assert_eq!(tine.env.text(CSS).as_deref(), Some(OLD));
        tine.env.set_allowed("/graph/logseq", true, true).unwrap();
        while answer(tine, &came) != StylesSaved::Yes {}
        assert_eq!(tine.env.text(CSS).as_deref(), Some(MINE));
    });
}

/// Killed wherever it may be, while another program writes too: the file holds one of the texts whole; if it was said that it is saved,
/// and nobody has written since, it is that one.
#[test]
fn whole_or_not_at_all() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        has_files(&env);
        sim.program("tine", |env| {
            let Some(mut tine) = opens(env) else { return };
            if env.life() == 0 {
                let came = tine.authority.save_styles(held(OLD), held(MINE));
                if answer(&mut tine, &came) == StylesSaved::Yes {
                    env.put("/home/said", "yes");
                }
            }
            closes(&mut tine);
        });
        sim.limits = Limits {
            kills: 1,
            power_losses: 1,
            faults: 0,
            clock_jumps: 0,
            laggards: false,
            in_turn: true,
            steps: 20_000,
        };
        sim.run()?;
        let is_said = env.text("/home/said").is_some();
        match env.text(CSS).as_deref() {
            Some(MINE) => Ok(()),
            Some(OLD) if !is_said => Ok(()),
            other => Err(format!("{other:?}, {is_said}")),
        }
    };
    if let Some(failure) = every(&run, 1, 1500).failure {
        panic!("{failure}");
    }
}

//! How many runs a second one core makes: `cargo run --release --example speed`.

use sim_world::*;
use std::path::Path;
use std::time::{Duration, Instant};

const PAGE: &str = "/graph/a.md";

/// A page of so many lines, a program that saves it twice by a rename, two others, and every disaster.
fn situation(lines: usize) -> impl Fn(&mut Sim) -> Result<(), String> {
    let page: String = (0..lines).map(|i| format!("- line {i}\n")).collect();
    move |sim| {
        let env = sim.env();
        env.set("/", |s| *s = Settings::ext4().troubled());
        env.put(PAGE, &page);
        sim.program("saver", |env| {
            for i in 0..2 {
                let line = format!("- mine {i} {}", env.life());
                let _ = actors::editor_by_rename(env, Path::new(PAGE), &actors::adding(&line));
            }
        });
        sim.other("script", |env| drop(actors::append(env, Path::new(PAGE), "- script")));
        sim.other("logseq", |env| drop(actors::logseq(env, Path::new(PAGE), &actors::adding("- logseq"))));
        sim.limits = Limits {
            kills: 1,
            power_losses: 1,
            faults: 1,
            clock_jumps: 1,
            laggards: true,
            in_turn: false,
            steps: 1000,
        };
        sim.run()?;
        let _ = sim.check(&[Place::plain("/graph")], Duration::from_secs(5));
        Ok(())
    }
}

fn main() {
    for lines in [3, 100, 2000] {
        let situation = situation(lines);
        let (start, mut runs) = (Instant::now(), 0);
        while start.elapsed() < Duration::from_secs(2) {
            assert!(by_chance(&situation, runs..runs + 100).is_none());
            runs += 100;
        }
        println!(
            "a page of {lines} lines, by chance: {:.0} runs a second",
            runs as f64 / start.elapsed().as_secs_f64()
        );
    }
    let start = Instant::now();
    let searched = every(&situation(3), 2, 200_000);
    let rate = searched.runs as f64 / start.elapsed().as_secs_f64();
    println!(
        "every run with at most 2 oddities: {} runs, all: {}, {rate:.0} a second",
        searched.runs, searched.complete
    );
}

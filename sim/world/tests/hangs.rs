//! A program under test that computes without an end is told, and the tests end: seen from outside, as this test in a process
//! of its own.
use sim_world::{Sim, by_chance, may_compute_for};
use std::time::Duration;

const IS_WITHIN: &str = "SIM_WORLD_HANGS";

fn computes_for_ever(sim: &mut Sim) -> Result<(), String> {
    sim.program("tine", |env| {
        env.edit_for_good("/a.md", |_| "- one".to_owned());
        loop {
            std::hint::spin_loop();
        }
    });
    sim.run()
}

#[test]
fn a_program_that_computes_for_ever_is_told() {
    if std::env::var_os(IS_WITHIN).is_some() {
        may_compute_for(Duration::from_millis(200));
        by_chance(&computes_for_ever, 0..1);
        return;
    }
    let mut test = std::process::Command::new(std::env::current_exe().unwrap());
    let test = test.args(["a_program_that_computes_for_ever_is_told", "--exact", "--nocapture"]).env(IS_WITHIN, "yes");
    let out = test.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "{said}");
    assert!(
        said.contains("a_program_that_computes_for_ever_is_told has computed for 200ms without a call, after"),
        "{said}"
    );
    assert!(said.contains("to run it again: ["), "{said}");
}

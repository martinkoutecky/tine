//! Naive savers, each of which the world must catch, and a careful one, which must pass where the naive ones fail.
//! `cargo test --test savers -- --nocapture` shows the shortest failing run of each.

use sim_world::*;
use std::io::Result;
use std::path::Path;
use std::time::Duration;

const PAGE: &str = "/graph/a.md";
type Saver = fn(&Env, &str) -> Result<()>;

/// Reads the page and writes it with one line more, in place.
fn in_place(env: &Env, line: &str) -> Result<()> {
    let file = env.open(Path::new(PAGE), Open { write: true, ..Open::default() })?;
    let mut text = read_all(env, &file)?;
    text.extend_from_slice(line.as_bytes());
    env.truncate(&file, 0)?;
    write_all(env, &file, 0, &text)?;
    env.flush(&file)
}

fn read(env: &Env, path: &str) -> Result<Vec<u8>> {
    read_all(env, &env.open(Path::new(path), Open::default())?)
}

fn write_beside(env: &Env, text: &[u8], flush: bool) -> Result<()> {
    let how = Open { write: true, make: Make::IfMissing, empty: true, follow: false };
    let file = env.open(Path::new("/graph/a.tmp"), how)?;
    write_all(env, &file, 0, text)?;
    if flush { env.flush(&file) } else { Ok(()) }
}

/// Writes a new file and renames it over the old one, but never flushes.
fn rename_without_flush(env: &Env, line: &str) -> Result<()> {
    let mut text = read(env, PAGE)?;
    text.extend_from_slice(line.as_bytes());
    write_beside(env, &text, false)?;
    env.rename(Path::new("/graph/a.tmp"), Path::new(PAGE), Rename::Over)
}

/// Flushes everything, and looks once more whether the page has changed before it replaces it.
fn check_then_write(env: &Env, line: &str) -> Result<()> {
    loop {
        let old = read(env, PAGE)?;
        let text = [&old, line.as_bytes()].concat();
        write_beside(env, &text, true)?;
        if read(env, PAGE)? == old {
            env.rename(Path::new("/graph/a.tmp"), Path::new(PAGE), Rename::Over)?;
            return env.flush_folder(Path::new("/graph"));
        }
    }
}

/// Swaps the new file with the page and looks at what it got: only that is sure to be what it replaced.
fn swap_then_look(env: &Env, line: &str) -> Result<()> {
    let mut known = read(env, PAGE)?;
    let mut text = [&known, line.as_bytes()].concat();
    loop {
        write_beside(env, &text, true)?;
        env.rename(Path::new("/graph/a.tmp"), Path::new(PAGE), Rename::Swap)?;
        env.flush_folder(Path::new("/graph"))?;
        let got = read(env, "/graph/a.tmp")?;
        if got == known {
            return env.remove(Path::new("/graph/a.tmp"));
        }
        // somebody was between: what they wrote, and our line, go on top of what stands there now
        known = std::mem::replace(&mut text, [&got, line.as_bytes()].concat());
    }
}

/// The user adds a line, and once the saver says that it is saved, it must stand. Another program may add one too.
fn situation(
    saver: Saver,
    drive: fn() -> Settings,
    other: bool,
    limits: Limits,
) -> impl Fn(&mut Sim) -> std::result::Result<(), String> {
    move |sim| {
        let env = sim.env();
        env.put("/graph/x", "");
        env.set("/", |s| *s = drive());
        env.put(PAGE, "- before");
        sim.program("saver", move |env| {
            if env.life() == 0 && saver(env, "\n- mine").is_ok() {
                env.wrote("- mine");
                env.say("says it is saved");
            }
        });
        if other {
            sim.other("editor", |env| env.edit(PAGE, actors::adding("- theirs")));
        }
        sim.limits = limits;
        sim.run()?;
        sim.check(&[Place::plain("/graph")], Duration::ZERO)
    }
}

const KILL: Limits =
    Limits { kills: 1, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 1000 };
const POWER: Limits = Limits { kills: 0, power_losses: 1, ..KILL };
const OTHERS: Limits = Limits { kills: 0, laggards: true, ..KILL };

fn shortest(name: &str, situation: Situation) -> Failure {
    let searched = every(situation, 4, 1_000_000);
    let failure = searched.failure.unwrap_or_else(|| panic!("{name} must be caught"));
    println!("{name}, found among {} runs: {failure}", searched.runs);
    assert!(replay(situation, &failure.picks).is_some());
    let by_chance = by_chance(situation, 0..100_000).unwrap_or_else(|| panic!("{name} must be caught by chance"));
    assert!(by_chance.oddities() >= failure.oddities(), "the search missed a shorter one");
    failure
}

fn passes(name: &str, situation: Situation, most: usize) {
    let searched = every(situation, most, 3_000_000);
    if let Some(failure) = searched.failure {
        panic!("{name}: {failure}");
    }
    assert!(searched.complete, "{name}: too many runs");
    println!("{name}: nothing found in {} runs", searched.runs);
    if let Some(failure) = by_chance(situation, 0..20_000) {
        panic!("{name}, by chance: {failure}");
    }
}

#[test]
fn in_place_is_caught() {
    assert_eq!(shortest("in place, killed", &situation(in_place, Settings::plain, false, KILL)).oddities(), 1);
    shortest("in place, power loss", &situation(in_place, Settings::ext4, false, POWER));
}

#[test]
fn rename_without_flush_is_caught() {
    for (name, drive) in
        [("plain", Settings::plain as fn() -> Settings), ("APFS", Settings::apfs), ("NTFS", Settings::ntfs)]
    {
        shortest(&format!("rename without flush, {name}"), &situation(rename_without_flush, drive, false, POWER));
    }
    // Even if it claims nothing, the old text is lost, but on ext4, which keeps the content with the rename.
    let claims_nothing: Saver = |env, line| rename_without_flush(env, line).and(Err(std::io::ErrorKind::Other.into()));
    for (name, drive) in
        [("plain", Settings::plain as fn() -> Settings), ("APFS", Settings::apfs), ("NTFS", Settings::ntfs)]
    {
        let failure = shortest(&format!("it claims nothing, {name}"), &situation(claims_nothing, drive, false, POWER));
        assert!(failure.why.contains("before"), "{failure}");
    }
    passes("it claims nothing, ext4", &situation(claims_nothing, Settings::ext4, false, POWER), 6);
    // A kill alone does it no harm.
    passes("rename without flush, killed", &situation(rename_without_flush, Settings::plain, false, KILL), 4);
    shortest("rename without flush, ext4", &situation(rename_without_flush, Settings::ext4, false, POWER));
}

#[test]
fn check_then_write_is_caught() {
    let failure = shortest("check then write", &situation(check_then_write, Settings::plain, true, OTHERS));
    assert!(failure.why.contains("theirs"));
    passes("check then write, alone", &situation(check_then_write, Settings::plain, false, POWER), 6);
}

#[test]
fn the_careful_saver_passes() {
    for (name, drive) in
        [("plain", Settings::plain as fn() -> Settings), ("ext4", Settings::ext4), ("APFS", Settings::apfs)]
    {
        passes(&format!("swap then look, power loss, {name}"), &situation(swap_then_look, drive, false, POWER), 6);
        passes(&format!("swap then look, killed, {name}"), &situation(swap_then_look, drive, false, KILL), 6);
    }
    passes("swap then look, with an editor", &situation(swap_then_look, Settings::plain, true, OTHERS), 3);
}

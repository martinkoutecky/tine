//! Running one situation many times: again exactly, by chance, or in every way there is, with few oddities first.

use crate::{choices::Choices, run::Sim};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

/// Builds a world, runs it (`sim.run()?`) and says what is wrong afterwards. It must do the same each time,
/// but for what it asks `sim.choose`.
pub type Situation<'a> = &'a dyn Fn(&mut Sim) -> Result<(), String>;

pub struct Failure {
    pub why: String,
    /// The run: `replay` takes it.
    pub picks: Vec<u32>,
    pub steps: usize,
    /// What happened, call by call.
    pub story: Vec<String>,
}

impl Failure {
    pub fn oddities(&self) -> usize {
        self.picks.iter().filter(|p| **p != 0).count()
    }

    /// Fewer oddities first, then fewer steps.
    fn size(&self) -> (usize, usize, usize) {
        (self.oddities(), self.steps, self.picks.len())
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(
            f,
            "{}\n  {} steps, {} oddities; to run it again: {:?}",
            self.why,
            self.steps,
            self.oddities(),
            self.picks
        )?;
        self.story.iter().try_for_each(|line| writeln!(f, "  {line}"))
    }
}

/// The same run once more, with its story. `None`: nothing went wrong.
pub fn replay(situation: Situation, picks: &[u32]) -> Option<Failure> {
    one(situation, Choices::given(picks.to_vec()), true).1
}

/// Every seed below counts from `FROM` in the environment: who runs for long sets it, and new cases come each time.
fn choices(seed: u64) -> Choices {
    Choices::by_chance(std::env::var("FROM").map_or(0, |n| n.parse::<u64>().unwrap()) + seed)
}

/// What happens with this seed, step by step, and whether it goes wrong. The same each time, or runs can't be repeated.
pub fn story_of(situation: Situation, seed: u64) -> String {
    match one(&|sim| situation(sim).and(Err("nothing went wrong".into())), choices(seed), true).1 {
        Some(failure) => failure.to_string(),
        None => unreachable!("it always ends with an error"),
    }
}

/// Runs the seeds one after the other. The first failure is made small before it is returned.
pub fn by_chance(situation: Situation, seeds: std::ops::Range<u64>) -> Option<Failure> {
    let found = seeds.into_iter().find_map(|seed| one(situation, choices(seed), false).1)?;
    Some(smaller(situation, found))
}

pub struct Searched {
    pub runs: usize,
    /// Every run with at most that many oddities was made (or a failure was found before).
    pub complete: bool,
    /// The smallest there is with so few oddities, if `complete`.
    pub failure: Option<Failure>,
}

/// Every run with no oddity, then every run with one, and so on. It stops after the first number of oddities
/// with a failure, or after `most_runs`.
pub fn every(situation: Situation, most_oddities: usize, most_runs: usize) -> Searched {
    let mut runs = 0;
    for allowed in 0..=most_oddities {
        let mut best: Option<Failure> = None;
        let mut picks = Some(Vec::new());
        while let Some(these) = picks {
            if runs == most_runs {
                return Searched { runs, complete: false, failure: best.and_then(|b| replay(situation, &b.picks)) };
            }
            let (taken, failure) = one(situation, Choices::given(these), false);
            runs += 1;
            if let Some(f) = failure
                && best.as_ref().is_none_or(|b| f.size() < b.size())
            {
                best = Some(f);
            }
            picks = following(&taken, allowed);
        }
        if let Some(b) = best {
            return Searched { runs, complete: true, failure: replay(situation, &b.picks) };
        }
    }
    Searched { runs, complete: true, failure: None }
}

/// The next list of picks in order, with at most so many that are not 0.
fn following(taken: &[(u32, u32)], allowed: usize) -> Option<Vec<u32>> {
    let mut before = taken.iter().filter(|t| t.0 != 0).count();
    for (i, &(picked, of)) in taken.iter().enumerate().rev() {
        before -= usize::from(picked != 0);
        if picked + 1 < of && before < allowed {
            return Some(taken[..i].iter().map(|t| t.0).chain([picked + 1]).collect());
        }
    }
    None
}

/// Takes one oddity after the other away, or makes it a simpler one, as long as something still goes wrong; not for ever,
/// as a run without an end is long.
fn smaller(situation: Situation, mut found: Failure) -> Failure {
    let mut steps = 0;
    'again: loop {
        for i in 0..found.picks.len() {
            for simpler in 0..found.picks[i].min(4) {
                let mut picks = found.picks.clone();
                picks[i] = simpler;
                steps += found.steps;
                if steps > 2_000_000 {
                    return replay(situation, &found.picks).unwrap_or(found);
                }
                if let (_, Some(f)) = one(situation, Choices::given(picks), false)
                    && f.size() < found.size()
                {
                    found = f;
                    continue 'again;
                }
            }
        }
        return replay(situation, &found.picks).unwrap_or(found);
    }
}

thread_local!(static QUIET: Cell<bool> = const { Cell::new(false) });
// Where the last panic of a run was.
thread_local!(static PLACE: RefCell<String> = const { RefCell::new(String::new()) });

/// Where a panic was that the program under test has survived: it has a fault all the same.
pub fn survived_panic() -> Option<String> {
    Some(PLACE.take()).filter(|place| !place.is_empty())
}

/// One run. A panic of a program or of the situation is a failure like any other.
fn one(situation: Situation, choices: Choices, story: bool) -> (Vec<(u32, u32)>, Option<Failure>) {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if QUIET.get() {
                PLACE.replace(info.location().map(ToString::to_string).unwrap_or_default());
            } else {
                before(info)
            }
        }));
    });
    let mut sim = Sim::new(choices, story);
    PLACE.take();
    QUIET.set(true);
    let result = catch_unwind(AssertUnwindSafe(|| situation(&mut sim)));
    QUIET.set(false);
    let why = match result {
        Ok(Ok(())) => None,
        Ok(Err(why)) => Some(why),
        Err(panic) => {
            let said = panic.downcast_ref::<String>().map(String::as_str).or(panic.downcast_ref::<&str>().copied());
            Some(format!("panic at {}: {}", PLACE.take(), said.unwrap_or_default()))
        }
    };
    let (choices, steps, story) = sim.end();
    let failure = why.map(|why| Failure { why, picks: choices.picks(), steps, story });
    (choices.taken, failure)
}

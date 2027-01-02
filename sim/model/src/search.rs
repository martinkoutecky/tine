//! All moments that can be reached in a case, each once, the nearest first: so the first failure is a shortest one.

use crate::rule::Rules;
use crate::state::{Case, State};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::hash::{Hash, Hasher};

pub struct Found {
    /// Different moments looked at.
    pub states: usize,
    /// Moments with nothing left to do; if there are none, the case shows nothing.
    pub at_rest: usize,
    /// No moment was left out.
    pub complete: bool,
    pub failure: Option<Failure>,
}

pub struct Failure {
    pub why: String,
    pub story: Vec<String>,
}

pub fn search(case: &Case, rules: Rules, most: usize) -> Found {
    let start = State::new(case, rules);
    // For each moment: the one it came from, and which of its followers it is. The states themselves are not kept.
    let mut came: Vec<(u32, u16)> = vec![(0, 0)];
    let mut seen: HashMap<u128, u32> = HashMap::from([(mark(&start), 0)]);
    let mut now = VecDeque::from([(0u32, start)]);
    let mut at_rest = 0;
    // From a moment to one that follows by itself; and the moments that are at rest.
    let mut steps: Vec<(u32, u32)> = vec![];
    let mut good: Vec<u32> = vec![];
    let failed = |came: &Vec<_>, at_rest, why, story| Found {
        states: came.len(),
        at_rest,
        complete: false,
        failure: Some(Failure { why, story }),
    };
    while came.len() <= most
        && let Some((id, state)) = now.pop_front()
    {
        if let Some(why) = state.wrong() {
            return failed(&came, at_rest, why, story(case, rules, &came, id).0);
        }
        if state.is_at_rest() {
            at_rest += 1;
            good.push(id);
        }
        for (which, (event, next)) in state.next(case).into_iter().enumerate() {
            let to = *seen.entry(mark(&next)).or_insert(came.len() as u32);
            if event.comes_by_itself(&state) {
                steps.push((id, to));
            }
            if to as usize == came.len() {
                came.push((id, which as u16));
                now.push_back((to, next));
            }
        }
    }
    let complete = now.is_empty();
    // What was not looked at any more may lead to rest.
    good.extend(now.iter().map(|(id, _)| *id));
    if let Some(id) = never_rests(came.len(), &steps, good) {
        let (mut story, state) = story(case, rules, &came, id);
        story.push("---- from here on nothing leads to rest, unless somebody else does something:".into());
        story.extend(round(case, state));
        return Found { complete, ..failed(&came, at_rest, "it goes round for ever".into(), story) };
    }
    Found { states: came.len(), at_rest, complete, failure: None }
}

/// The first moment from which no way leads to a good one: backwards from those.
fn never_rests(moments: usize, steps: &[(u32, u32)], mut good: Vec<u32>) -> Option<u32> {
    let mut before = steps.to_vec();
    before.sort_unstable_by_key(|(_, to)| *to);
    let mut leads = vec![false; moments];
    while let Some(id) = good.pop() {
        if !std::mem::replace(&mut leads[id as usize], true) {
            let first = before.partition_point(|(_, to)| *to < id);
            good.extend(before[first..].iter().take_while(|(_, to)| *to == id).map(|(from, _)| *from));
        }
    }
    leads.iter().position(|leads| !leads).map(|id| id as u32)
}

/// From there the way into the innermost round, and that round once.
fn round(case: &Case, state: State) -> Vec<String> {
    let mut ids = HashMap::from([(mark(&state), 0)]);
    let mut states = vec![state];
    let mut ways: Vec<Vec<(String, usize)>> = vec![];
    while let Some(state) = states.get(ways.len()).cloned() {
        let mut ways_on = vec![];
        for (event, next) in state.next(case).into_iter().filter(|(event, _)| event.comes_by_itself(&state)) {
            let id = *ids.entry(mark(&next)).or_insert(states.len());
            if id == states.len() {
                states.push(next);
            }
            ways_on.push((event.to_string(), id));
        }
        ways.push(ways_on);
        if ways.len() == 2000 {
            return vec!["(more than 2000 moments)".into()];
        }
    }
    // All that can be reached, each with the moment before it and what happened in between.
    let reached = |start: usize| {
        let mut came: Vec<(usize, usize, &str)> = vec![(start, 0, "")];
        let mut seen = HashSet::from([start]);
        let mut i = 0;
        while i < came.len() {
            let on = ways[came[i].0].iter().filter(|(_, to)| seen.insert(*to));
            came.extend(on.map(|(event, to)| (*to, i, &event[..])).collect::<Vec<_>>());
            i += 1;
        }
        came
    };
    let all = reached(0);
    let mut i = (0..all.len()).min_by_key(|i| reached(all[*i].0).len()).unwrap();
    let mut now = all[i].0;
    let mut story = vec![];
    while i > 0 {
        story.push(all[i].2.to_string());
        i = all[i].1;
    }
    story.reverse();
    story.push("---- and this again and again:".into());
    let mut seen = HashSet::new();
    while seen.insert(now)
        && let Some((event, next)) = ways[now].last()
    {
        story.push(event.clone());
        now = *next;
    }
    story
}

/// 128 bits instead of the state; that two states share them is not to be expected in billions of years.
fn mark(state: &State) -> u128 {
    let one = |salt: u8| {
        let mut hasher = DefaultHasher::new();
        salt.hash(&mut hasher);
        state.hash(&mut hasher);
        hasher.finish()
    };
    (one(0) as u128) << 64 | one(1) as u128
}

fn story(case: &Case, rules: Rules, came: &[(u32, u16)], mut id: u32) -> (Vec<String>, State) {
    let mut way = vec![];
    while id != 0 {
        let (before, which) = came[id as usize];
        way.push(which);
        id = before;
    }
    let mut state = State::new(case, rules);
    let mut story = vec![];
    for which in way.into_iter().rev() {
        let (event, next) = state.next(case).swap_remove(which as usize);
        story.push(event.to_string());
        state = next;
    }
    (story, state)
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "{}", self.why)?;
        self.story.iter().try_for_each(|line| writeln!(f, "    {line}"))
    }
}

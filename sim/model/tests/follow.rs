//! Is `Follow` a fair referee? The model itself plays the store, at random: with all rules it must agree, and without one
//! that shows in the calls, and often enough at random, it must not.

use sim_model::authority::Wish::*;
use sim_model::follow::{Disagreement, Follow, Seen};
use sim_model::others::{How, Other, What};
use sim_model::rule::{Rule, Rules};
use sim_model::state::{Case, Disasters, Event, State};
use sim_model::store::Outcome;
use sim_model::text::Text;
use sim_model::world::*;

const P: Path = Path::P;
const Q: Path = Path::Q;

/// What the test beside the real store would tell of one step.
fn told(event: &Event, before: &State, after: &State) -> Vec<Seen> {
    let mut told = vec![];
    if let Some(errand) = after.saved_loosely().filter(|e| before.saved_loosely() != Some(*e)) {
        told.push(Seen::Loose(errand));
    }
    match event {
        Event::Call(_, call, answer) => {
            told.extend(call_told(call, if *answer == Answer::Failed { Luck::Fails } else { Luck::Good }));
        }
        Event::CallFails(_, call, luck) => told.extend(call_told(call, *luck)),
        Event::Ends(_, Outcome::CarriedOut { last, .. }) => told.push(Seen::Finished(last.n)),
        Event::Other(..) => {
            let (was, is) = (before.world.files(), after.world.files());
            let changed = is.iter().filter(|f| !was.contains(f)).map(|(name, text)| Seen::Other(*name, Some(*text)));
            told.extend(changed);
            let is_gone = |name: &Name| !is.iter().any(|(n, _)| n == name);
            told.extend(was.iter().filter(|(n, _)| is_gone(n)).map(|(name, _)| Seen::Other(*name, None)));
        }
        Event::Killed(_) => told.push(Seen::Killed),
        Event::PowerLost => told.push(Seen::PowerLost { files: after.world.files(), logs: after.world.logs() }),
        _ => {}
    }
    told
}

fn call_told(call: &Call, luck: Luck) -> Vec<Seen> {
    match *call {
        Call::RenameOver(Name::Part(n, _), to) => {
            let Some(text) = TEXT_OF_PART.with(|t| t.get()) else { return vec![] };
            let whole = Seen::Whole(n, text, luck);
            if to == Name::Temp(n) || luck == Luck::Fails {
                vec![whole]
            } else {
                vec![Seen::Whole(n, text, Luck::Good), Seen::Call(Call::RenameOver(Name::Temp(n), to), luck)]
            }
        }
        Call::MakeLog(..)
        | Call::Append(..)
        | Call::FlushLog(_)
        | Call::FlushLogFolder
        | Call::DropLog(_)
        | Call::Keep(_) => {
            vec![Seen::Call(call.clone(), luck)]
        }
        Call::RenameOver(..) | Call::RenameIfFree(..) | Call::Swap(..) => vec![Seen::Call(call.clone(), luck)],
        Call::Remove(name) if !matches!(name, Name::Part(..)) => vec![Seen::Call(call.clone(), luck)],
        _ => vec![],
    }
}
thread_local!(static TEXT_OF_PART: std::cell::Cell<Option<Text>> = const { std::cell::Cell::new(None) });

fn cases() -> Vec<Case> {
    let t = Text::of;
    let wishes = [
        vec![Write(P, t("c")), Erase(P, t("c")), Write(P, t("e"))],
        vec![Write(P, t("c")), Delete(P), Write(P, t("d"))],
        vec![Write(P, t("c")), Move(t("b"), P, Q), Write(Q, t("d"))],
    ];
    let n = Disasters::default();
    let left = [
        Disasters { kills: 2, powers: 1, ..n },
        Disasters { faults: 2, kills: 1, ..n },
        Disasters { own_full: 1, notes_full: 1, kills: 1, ..n },
        Disasters { powers: 2, ten_minutes: 1, ..n },
    ];
    let others = [
        vec![],
        vec![Other::new(P, How::Replaces, What::Adds(t("d")))],
        vec![Other::new(P, How::HeldOpen, What::Changes(t("b")))],
        vec![Other::new(P, How::InPieces, What::Drops(t("b")))],
    ];
    let mut cases = vec![];
    for (swap, tears) in [(true, false), (false, false), (false, true)] {
        for (wishes, left, others) in
            wishes.iter().flat_map(|w| left.iter().flat_map(|l| others.iter().map(|o| (w.clone(), *l, o.clone()))))
        {
            let drive = Drive { swap, journal: false, tears };
            cases.push(Case { drive, pages: [Some(t("a b")), Some(t("e"))], wishes, others, left });
        }
    }
    cases
}

/// One run at random; the first disagreement, with what had happened.
fn walk(case: &Case, rules: Rules, seed: u64) -> Result<usize, (Disagreement, Vec<String>)> {
    let mut chance = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut follow = Follow::new(case.pages, case.drive.swap);
    let mut state = State::new(case, rules);
    let (mut story, mut steps) = (vec![], 0);
    while steps < 400 {
        let mut next = state.next(case);
        if next.is_empty() {
            break;
        }
        chance ^= chance << 13;
        chance ^= chance >> 7;
        chance ^= chance << 17;
        // Disasters only now and then, or all of them would come at the very beginning.
        let is_disaster = |e: &Event| matches!(e, Event::Killed(_) | Event::PowerLost | Event::CallFails(..));
        if chance >> 32 & 15 != 0 && next.iter().any(|(e, _)| !is_disaster(e)) {
            next.retain(|(e, _)| !is_disaster(e));
        }
        let (event, after) = next.swap_remove(chance as usize % next.len());
        story.push(event.to_string());
        if let Event::Call(_, Call::RenameOver(part @ Name::Part(..), _), _)
        | Event::CallFails(_, Call::RenameOver(part @ Name::Part(..), _), _) = &event
        {
            TEXT_OF_PART.with(|t| t.set(state.world.holds(*part)));
        }
        for seen in told(&event, &state, &after) {
            steps += 1;
            follow.saw(seen).map_err(|d| (d, story.clone()))?;
        }
        state = after;
    }
    Ok(steps)
}

/// `RUNS=800 FROM=1000`: more of them, and others.
fn seeds() -> std::ops::Range<u64> {
    let [runs, from] =
        [("RUNS", 20), ("FROM", 0)].map(|(name, usual)| std::env::var(name).map_or(usual, |n| n.parse().unwrap()));
    from..from + runs
}

#[test]
fn agrees_with_the_model() {
    let mut steps = 0;
    for (i, case) in cases().iter().enumerate() {
        for seed in seeds() {
            match walk(case, Rules::ALL, seed + 1000 * i as u64) {
                Ok(n) => steps += n,
                Err((disagreement, story)) => panic!("{}\n{disagreement}\nin {case:?}, seed {seed}", story.join("\n")),
            }
        }
    }
    println!("{steps} steps compared");
}

#[test]
fn sees_a_broken_rule() {
    let rules = [
        Rule::FlushTheLog,
        Rule::EarlierFirst,
        Rule::NumberTells,
        Rule::LookTwice,
        Rule::NewLogCountsAlone,
        Rule::FlushWhatWasRead,
    ];
    let is_seen = |rule: &Rule| {
        let rules = Rules::ALL.without(*rule);
        cases().iter().enumerate().any(|(i, case)| (seeds()).any(|s| walk(case, rules, s + 1000 * i as u64).is_err()))
    };
    let unseen: Vec<_> = rules.iter().filter(|rule| !is_seen(rule)).collect();
    assert!(unseen.is_empty(), "left out and not noticed: {unseen:?}");
}

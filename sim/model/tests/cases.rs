//! All small cases: what is wished, who else writes, and what goes wrong, each with each. See the head of the library.

use sim_model::rule::{ALL, Rule, Rules};
use sim_model::search::search;
use sim_model::state::{Case, Disasters};
use sim_model::{authority::Wish, authority::Wish::*, others::*, text::Text, world::*};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const P: Path = Path::P;
const Q: Path = Path::Q;

fn wishes() -> Vec<(&'static str, Vec<Wish>)> {
    let t = Text::of;
    vec![
        ("nothing", vec![]),
        ("write", vec![Write(P, t("c"))]),
        ("write,write", vec![Write(P, t("c")), Write(P, t("e"))]),
        ("write,erase", vec![Write(P, t("c")), Erase(P, t("c"))]),
        ("erase", vec![Erase(P, t("b"))]),
        ("empty", vec![Erase(P, t("a b"))]),
        ("empty,write", vec![Erase(P, t("a b")), Write(P, t("c"))]),
        ("erase,write", vec![Erase(P, t("b")), Write(P, t("c"))]),
        ("change", vec![Write(P, t("b"))]),
        ("delete", vec![Delete(P)]),
        ("delete,write", vec![Delete(P), Write(P, t("c"))]),
        ("delete,write q", vec![Delete(P), Write(Q, t("c"))]),
        ("write,delete", vec![Write(P, t("c")), Delete(P)]),
        ("move", vec![Move(t("b"), P, Q)]),
        ("write,move", vec![Write(P, t("c")), Move(t("c"), P, Q)]),
        ("move,write", vec![Move(t("b"), P, Q), Write(P, t("c"))]),
        ("move,write q", vec![Move(t("b"), P, Q), Write(Q, t("c"))]),
        ("recase", vec![Recase(P)]),
        ("write,recase", vec![Write(P, t("c")), Recase(P)]),
        ("recase,write", vec![Recase(P), Write(P, t("c"))]),
        ("rename", vec![Rename(P, Q)]),
        ("write,rename", vec![Write(P, t("c")), Rename(P, Q)]),
        ("rename,write", vec![Rename(P, Q), Write(Q, t("c"))]),
    ]
}

fn disasters() -> Vec<(&'static str, Disasters)> {
    let n = Disasters::default();
    vec![
        ("-", n),
        ("2 kills", Disasters { kills: 2, ..n }),
        ("1 kill 1 power", Disasters { kills: 1, powers: 1, ..n }),
        ("1 fault 1 kill", Disasters { faults: 1, kills: 1, ..n }),
        ("1 fault 1 power", Disasters { faults: 1, powers: 1, ..n }),
        ("2 faults", Disasters { faults: 2, ..n }),
        ("2 powers", Disasters { powers: 2, ..n }),
        ("three", Disasters { kills: 1, faults: 1, powers: 1, ..n }),
        ("four", Disasters { kills: 1, faults: 2, powers: 1, ..n }),
        ("2 kills 1 power", Disasters { kills: 2, powers: 1, ..n }),
        ("own full", Disasters { own_full: 1, ..n }),
        ("own full, kill", Disasters { own_full: 1, kills: 1, ..n }),
        ("both full", Disasters { own_full: 1, notes_full: 1, ..n }),
        ("ten minutes", Disasters { ten_minutes: 2, ..n }),
        ("ten minutes, power", Disasters { ten_minutes: 1, powers: 1, ..n }),
        ("second", Disasters { second: 1, ..n }),
    ]
}

fn others() -> Vec<(String, Vec<Other>)> {
    let t = Text::of;
    let mut others = vec![
        ("deletes".into(), vec![Other::new(P, How::Replaces, What::Deletes)]),
        ("on Q".into(), vec![Other::new(Q, How::InPlace, What::Adds(t("d")))]),
        ("another device".into(), vec![Other::new(P, How::Syncs, What::Adds(t("d")))]),
    ];
    for how in [How::Replaces, How::InPlace, How::InPieces, How::HeldOpen, How::AwayAndBack, How::AwayForLong] {
        for what in [What::Adds(t("d")), What::Changes(t("b")), What::Drops(t("b")), What::Nothing] {
            others.push((format!("{how:?} {what:?}"), vec![Other::new(P, how, what)]));
        }
    }
    others
}

type Cases = Vec<(String, Case)>;

fn cases(others: &[(String, Vec<Other>)], disasters: &[(&str, Disasters)]) -> Cases {
    let mut cases = vec![];
    for (drive_name, swap, tears) in [("swap", true, false), ("no swap", false, false), ("tears", false, true)] {
        for (other, others) in others {
            for (wish, wishes) in wishes() {
                for (disaster, left) in disasters {
                    let q = if wish.contains("rename") { None } else { Some(Text::of("e")) };
                    let case = Case {
                        drive: Drive { swap, journal: false, tears },
                        pages: [Some(Text::of("a b")), q],
                        wishes: wishes.clone(),
                        others: others.clone(),
                        left: *left,
                    };
                    cases.push((format!("{drive_name} | {other} | {wish} | {disaster}"), case));
                }
            }
        }
    }
    let only = switch("ONLY").unwrap_or_default();
    cases.retain(|(name, _)| only.split(',').all(|part| name.contains(part)));
    // PART=3/20: the third of twenty parts of a long search.
    let Some(part) = switch("PART") else { return cases };
    let (part, of) = part.split_once('/').unwrap();
    let (part, of): (usize, usize) = (part.parse().unwrap(), of.parse().unwrap());
    cases.into_iter().skip(part - 1).step_by(of).collect()
}

fn switch(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

struct Sum {
    states: usize,
    /// Cases in which not everything was looked at.
    cut: Vec<String>,
    /// By drive and promise: how many cases, and the shortest run.
    broken: BTreeMap<String, (usize, usize, String)>,
}

/// Searches them all, four at a time, or until the first failure.
fn search_all(cases: &Cases, rules: Rules, most: usize, to_the_end: bool) -> Sum {
    let next = AtomicUsize::new(0);
    let sum = Mutex::new(Sum { states: 0, cut: vec![], broken: BTreeMap::new() });
    let work = || {
        while let Some((name, case)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
            let found = search(case, rules, most);
            let mut sum = sum.lock().unwrap();
            sum.states += found.states;
            if switch("PART").is_some() {
                // At once, so that a run that is ended early has not been for nothing.
                let end = if found.failure.is_some() {
                    "FAILS"
                } else if found.complete {
                    "all"
                } else {
                    "cut off"
                };
                println!("{name}: {} moments, {end}", found.states);
            }
            if let Some(failure) = found.failure {
                let promise = failure.why.split(['"', ':']).next().unwrap();
                let kind = format!("{} {promise}", name.split(' ').next().unwrap());
                let broken = sum.broken.entry(kind).or_insert((0, usize::MAX, String::new()));
                broken.0 += 1;
                if failure.story.len() < broken.1 {
                    (broken.1, broken.2) = (failure.story.len(), format!("{name}\n{failure}"));
                }
            } else if !found.complete {
                sum.cut.push(name.clone());
            } else {
                assert!(found.at_rest > 0, "{name}: it never comes to rest");
            }
            if !to_the_end && !sum.broken.is_empty() {
                return;
            }
        }
    };
    std::thread::scope(|s| (0..4).for_each(|_| drop(s.spawn(work))));
    sum.into_inner().unwrap()
}

fn holds(what: &str, cases: Cases, short: usize) {
    let most = switch("MOST").map_or(short, |most| most.parse().unwrap());
    let is_off = |rule: &Rule| switch("OFF").is_some_and(|off| off == format!("{rule:?}"));
    let rules = ALL.iter().filter(|rule| is_off(rule)).fold(Rules::ALL, |rules, rule| rules.without(*rule));
    let sum = search_all(&cases, rules, most, true);
    println!("{what}: {} cases, {} moments, {} cases cut off at {most}", cases.len(), sum.states, sum.cut.len());
    sum.cut.iter().for_each(|name| println!("  cut off: {name}"));
    for (cases, _, run) in sum.broken.values() {
        println!("== {cases} cases; the shortest run:\n{run}");
    }
    assert!(sum.broken.is_empty());
}

/// Two disasters at any moment.
#[test]
fn alone() {
    holds("alone", cases(&[("alone".into(), vec![])], &disasters()), 15_000);
}

/// Another program writes, and one disaster.
#[test]
fn with_another_program() {
    let n = Disasters::default();
    let one = [("-", n), ("kill", Disasters { kills: 1, ..n }), ("power", Disasters { powers: 1, ..n })];
    holds("with another program", cases(&others(), &one), 1_500);
}

/// M8 (H42): two others, the first of which may write into a file whose rename the power takes back. The second may take the
/// name meanwhile, or come later; and the power may go again before his text is on the page.
#[test]
#[ignore = "takes some minutes"]
fn written_into_our_file_and_taken_back() {
    let n = Disasters::default();
    let mut others = vec![];
    let then = What::Adds(Text::of("e"));
    for (name, path) in [("P", P), ("Q", Q)] {
        let first = Other::new(path, How::InPlace, What::Adds(Text::of("d")));
        for how in [How::Replaces, How::InPlace] {
            others.push((format!("then {how:?} on {name}"), vec![first.clone(), Other::new(path, how, then)]));
        }
    }
    let power = Disasters { powers: 1, ..n };
    let left = [
        ("power", power),
        ("2 powers", Disasters { powers: 2, ..n }),
        ("kill, power", Disasters { kills: 1, ..power }),
    ];
    holds("taken back", cases(&others, &left), 300_000);
}

/// A rule, and a case in which a promise breaks without it. What is not here: see `subagent-tasks/notes/storage-model.md`.
#[rustfmt::skip]
const NEEDED: &[(Rule, &str)] = &[
    (Rule::FlushTheLog, "swap | alone | write | 1 fault 1 power"),
    (Rule::NumberWhenWhole, "swap | alone | write | 1 fault 1 power"),
    (Rule::FlushTheText, "swap | alone | write | -"),
    (Rule::FlushAfterTheSwap, "swap | alone | write | -"),
    (Rule::Look, "swap | Replaces Adds(\"d\") | write | -"),
    (Rule::LookTwice, "swap | Replaces Adds(\"d\") | write | kill"),
    (Rule::AlsoAfterARestart, "swap | Replaces Adds(\"d\") | write | kill"),
    (Rule::OneEntry, "swap | alone | move | 2 kills"),
    (Rule::NumberTells, "swap | Replaces Adds(\"d\") | write,erase | power"),
    (Rule::WhichVersion, "swap | Replaces Adds(\"d\") | move | -"),
    (Rule::KeptTexts, "swap | deletes | write | -"),
    (Rule::KeepFirst, "swap | deletes | write | -"),
    (Rule::LessIsBelievedSlowly, "swap | InPlace Adds(\"d\") | move | -"),
    (Rule::VoidFirst, "swap | alone | delete | 1 fault 1 power"),
    (Rule::NeverFlushAgain, "swap | alone | write | 2 faults"),
    (Rule::NewLogCountsAlone, "swap | alone | rename | 1 fault 1 kill"),
    (Rule::StrikeBeforeRefusing, "swap | alone | rename | 1 fault 1 power"),
    (Rule::RemoveOnlyWhatIsLogged, "swap | alone | write,write | own full, kill"),
    (Rule::GoOnWithoutRoom, "swap | alone | write,write | own full, kill"),
    (Rule::FirstTimeIsNoSecond, "swap | Replaces Changes(\"b\") | write,delete | -"),
    (Rule::DroppedDeletionKeeps, "swap | Replaces Adds(\"d\") | write,delete | -"),
    (Rule::FlushWhatIsTakenIn, "swap | Replaces Changes(\"b\") | move | power"),
    (Rule::HisOldLinesAreKept, "swap | Replaces Nothing | erase | -"),
    (Rule::PageTells, "swap | alone | write | second"),
    (Rule::LookAndErrandAgree, "swap | Replaces Drops(\"b\") | move,write | -"),
    (Rule::TriedPutsNothingThere, "swap | on Q | rename | power"),
    (Rule::NobodyTakesAway, "tears | InPlace Adds(\"d\") | write | power"),
    (Rule::BeginThenRead, "swap | alone | write | second"),
    (Rule::PageWaitsForVoid, "swap | alone | delete,write | 2 faults"),
    (Rule::FlushWhatWasRead, "swap | alone | delete,write | 1 kill 1 power"),
    (Rule::ActsAreNotStruckHalf, "swap | alone | rename | 1 fault 1 power"),
    (Rule::RenamesTear, "tears | alone | delete,write | ten minutes, power"),
    (Rule::OtherNameFirst, "tears | alone | rename | 1 fault 1 power"),
    (Rule::OwnHalfIsNoVersion, "tears | alone | write,erase | 1 kill 1 power"),
    (Rule::WaitForTheOldWriter, "swap | alone | move | second"),
    (Rule::OneAppendAtATime, "swap | alone | write,delete | 1 fault 1 power"),
    (Rule::BroughtBackComesBack, "swap | InPlace Nothing | write | kill"),
    (Rule::MarkOfTheDrawer, "swap | another device | write | -"),
    (Rule::PartsAreOnesOwn, "swap | alone | erase | second"),
    (Rule::LookBeforeGivingUp, "swap | alone | delete | 2 faults"),
    (Rule::FlushBeforeTheSwap, "swap | InPlace Adds(\"d\") | write | power"),
    (Rule::FlushTheLogsName, "swap | alone | write | 1 fault 1 power"),
    (Rule::FlushBothFolders, "tears | alone | delete | 1 kill 1 power"),
];

#[test]
fn a_promise_breaks_without_each() {
    let n = Disasters::default();
    let mut all = cases(&[("alone".into(), vec![])], &disasters());
    let one = [("-", n), ("kill", Disasters { kills: 1, ..n }), ("power", Disasters { powers: 1, ..n })];
    all.extend(cases(&others(), &one));
    let most = switch("MOST").map_or(400_000, |most| most.parse().unwrap());
    let holds = |(rule, name): &&(Rule, &str)| {
        let (_, case) = all.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no case {name}"));
        let found = search(case, Rules::ALL.without(*rule), most);
        let why = found.failure.as_ref().map(|f| &f.why);
        println!("{rule:?}, {name}: {} moments, all: {}, {why:?}", found.states, found.complete);
        found.failure.is_none()
    };
    let unbroken: Vec<_> = NEEDED.iter().filter(holds).collect();
    assert!(unbroken.is_empty(), "nothing breaks: {unbroken:?}");
}

/// Each rule left out: which promise breaks? Takes long, so by hand; `OFF` names some of them.
#[test]
#[ignore = "takes some minutes"]
fn each_rule_is_needed() {
    let n = Disasters::default();
    let most = switch("MOST").map_or(250_000, |most| most.parse().unwrap());
    let alone = cases(&[("alone".into(), vec![])], &disasters());
    let one = [("-", n), ("kill", Disasters { kills: 1, ..n }), ("power", Disasters { powers: 1, ..n })];
    let with_others = cases(&others(), &one);
    let mut not_needed: Vec<Rule> = vec![];
    for rule in
        ALL.iter().filter(|rule| switch("OFF").is_none_or(|off| off.split(',').any(|name| name == format!("{rule:?}"))))
    {
        let rules = Rules::ALL.without(*rule);
        let sum = search_all(&alone, rules, most, false);
        let sum = if sum.broken.is_empty() { search_all(&with_others, rules, most, false) } else { sum };
        println!("######## without {rule:?}:");
        sum.broken.values().for_each(|(_, _, run)| println!("{run}"));
        if sum.broken.is_empty() {
            not_needed.push(*rule);
        }
    }
    println!("no run fails without {not_needed:?}");
}

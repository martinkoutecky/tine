//! Ordinary days. A page of eight lines, twelve steps, 2 to 40 seconds apart. We type a word behind a line or a new line; one other
//! program adds a line, changes a word, ticks a line off or removes one, from the file as it is, one time in eight from the
//! copy it read before our last word, never older than its own last text. It works on lines that we have not typed in
//! (`ANYWHERE=1`: on any). Words as in life. Right: every word that somebody wrote and nobody took away stands once, and
//! none that was taken away. `BACK=1`: once in the day the other program goes back to the text before (Undo, Git).
//! What another program had read is a guess (design/foreign-simple, 1), so this is a rate with a bar: 97 of 100 days right.
//! Counted on 31 December on 2,000 days: 99.7 %, 90 % with `ANYWHERE=1`, 57 % with `BACK=1`. A typed word that is neither on the
//! page nor kept is a fault on any day. `RUNS=1000 FROM=1` makes more days, `SHOWS=3,8` tells these step by step.
use authority::{Message, News, Spot, Type, What};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";

#[derive(Default)]
struct Day {
    story: Vec<String>,
    typed: BTreeSet<String>,
    removed: BTreeSet<String>,
    all: BTreeSet<String>,
    file: String,
    kept: Vec<String>,
}

fn words(text: &str) -> Vec<String> {
    text.split_ascii_whitespace().filter(|w| !["-", "TODO", "DONE"].contains(w)).map(str::to_owned).collect()
}

#[test]
fn ordinary_days() {
    let env = |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (from, runs, goes_back) = (env("FROM", 1), env("RUNS", 200), env("BACK", 0) == 1);
    let anywhere = env("ANYWHERE", 0) == 1;
    let shows = std::env::var("SHOWS").unwrap_or_default();
    let shows: Vec<u64> = shows.split(',').filter_map(|s| s.parse().ok()).collect();
    let mut found: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for seed in from..from + runs {
        let day = a_day(seed, goes_back, anywhere);
        let there = words(&day.file);
        let kept: Vec<String> = day.kept.iter().flat_map(|k| words(k)).collect();
        let times = |w: &String| there.iter().filter(|t| *t == w).count();
        let mut wrong = BTreeSet::new();
        for w in &day.all {
            match (times(w), day.removed.contains(w)) {
                (0, false) => _ = wrong.insert("missing"),
                (1, true) => _ = wrong.insert("back again"),
                (2.., _) => _ = wrong.insert("twice"),
                _ => {}
            }
        }
        if there.iter().any(|w| !day.all.contains(w)) {
            wrong.insert("NOBODY'S WORD");
        }
        if day.typed.iter().any(|w| times(w) == 0 && !day.removed.contains(w) && !kept.contains(w)) {
            wrong.insert("typed, neither there nor kept");
        }
        if shows.contains(&seed) {
            println!("day {seed} {wrong:?}\n{}\nkept {:?}", day.story.join("\n"), day.kept);
        }
        if !wrong.is_empty() {
            found.entry("days not right").or_default().push(seed);
        }
        for w in wrong {
            found.entry(w).or_default().push(seed);
        }
    }
    for (what, days) in &found {
        println!(
            "ordinary back={goes_back} anywhere={anywhere} {what}: {} of {runs} {:?}",
            days.len(),
            &days[..days.len().min(12)]
        );
    }
    assert_eq!(found.get("typed, neither there nor kept"), None, "days on which a typed word was lost");
    assert_eq!(found.get("NOBODY'S WORD"), None, "days on which two words became one");
    let wrong = found.get("days not right").map_or(0, Vec::len) as u64;
    if !goes_back && !anywhere {
        assert!(wrong * 100 <= runs * 3, "{wrong} of {runs} ordinary days not right: {found:?}");
    }
}

fn a_day(seed: u64, goes_back: bool, anywhere: bool) -> Day {
    let chance = std::cell::Cell::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let one_of = move |n: usize| {
        chance.set(chance.get().wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407));
        ((chance.get() >> 33) % n as u64) as usize
    };
    // every word is taken once
    let mut bag: Vec<String> = (0..8 * 4 + 12 * 2).map(sim_signs::word).collect();
    for i in (1..bag.len()).rev() {
        bag.swap(i, one_of(i + 1));
    }
    let bag = std::cell::RefCell::new(bag);
    let take = move || bag.borrow_mut().pop().unwrap();
    let mut first = String::new();
    for i in 0..8 {
        let line: Vec<String> = (0..2 + one_of(3)).map(|_| take()).collect();
        let (tab, todo) = (if i > 0 && one_of(4) == 0 { "\t" } else { "" }, if one_of(3) == 0 { "TODO " } else { "" });
        first += &format!("{tab}- {todo}{}\n", line.join(" "));
    }
    let day = std::rc::Rc::new(std::cell::RefCell::new(Day::default()));
    let told = day.clone();
    lives_with(
        &[("pages/a.md", &first.clone())],
        |_| {},
        move |tine: &mut Tine| {
            told.borrow_mut().all.extend(words(&first));
            told.borrow_mut().story.push(format!("{first:?}"));
            let mut row = Row::of(tine);
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            let mut before = first.clone();
            // the first words of the lines that we typed in; and whether the last step was ours
            let (mut ours, mut was_ours) = (BTreeSet::new(), false);
            let back_at = 3 + one_of(9);
            for step in 0..12 {
                let now = tine.env.text(A).unwrap_or_default();
                if goes_back && step == back_at {
                    // his own last change is taken back; what it brought is taken away, what it took is there again
                    let (had, has) = (words(&now), words(&before));
                    let mut told = told.borrow_mut();
                    told.removed.extend(had.iter().filter(|w| !has.contains(w)).cloned());
                    told.removed.retain(|w| !has.contains(w));
                    tine.env.put(A, &before);
                    was_ours = false;
                    told.story.push(format!("he goes back to {before:?}"));
                } else if one_of(2) == 0 {
                    let page = page(tine, "a");
                    let blocks: Vec<_> = page.blocks().collect();
                    let block = blocks[one_of(blocks.len())];
                    let spot = Spot { page: page.id, block: block.id, behind: block.behind(block.text().len()) };
                    ours.extend(words(block.text()).into_iter().next());
                    was_ours = true;
                    let word = take();
                    let wish = row.wishes(tine, What::Type(Type { spot, text: format!(" {word}"), instead_of: None }));
                    row.until_done(tine, wish);
                    let mut told = told.borrow_mut();
                    told.story.push(format!("we type {word}"));
                    told.all.insert(word.clone());
                    told.typed.insert(word);
                } else {
                    let is_old = one_of(8) == 0 && was_ours;
                    was_ours = false;
                    let read = if is_old { before.clone() } else { now.clone() };
                    let mut lines: Vec<String> = read.lines().map(str::to_owned).collect();
                    let is_free = |l: &String| anywhere || words(l).first().is_none_or(|w| !ours.contains(w));
                    let free: Vec<usize> = (0..lines.len()).filter(|i| is_free(&lines[*i])).collect();
                    if free.is_empty() {
                        continue;
                    }
                    let at = free[one_of(free.len())];
                    let mut told = told.borrow_mut();
                    match one_of(6) {
                        0..=2 => {
                            let (a, b) = (take(), take());
                            lines.insert(if one_of(2) == 0 { lines.len() } else { at + 1 }, format!("- {a} {b}"));
                            told.all.extend([a, b]);
                        }
                        3 => {
                            let of_line = words(&lines[at]);
                            if let Some(old) = of_line.get(one_of(of_line.len().max(1))) {
                                let new = take();
                                let line = lines[at].split(' ').map(|w| if w == old { new.as_str() } else { w });
                                lines[at] = line.collect::<Vec<_>>().join(" ");
                                told.removed.insert(old.clone());
                                told.all.insert(new);
                            }
                        }
                        4 => lines[at] = lines[at].replacen("TODO", "DONE", 1),
                        _ => {
                            told.removed.extend(words(&lines[at]));
                            lines.remove(at);
                        }
                    }
                    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
                    tine.env.put(A, &text);
                    told.story.push(format!("he{} {text:?}", if is_old { ", from the copy before," } else { "" }));
                }
                before = now;
                // now and then he comes before what is typed is saved
                passes(
                    tine,
                    if one_of(4) == 0 { Duration::from_millis(200) } else { SECOND * (2 + one_of(39) as u32) },
                );
                told.borrow_mut().story.push(format!("    file {:?}", tine.env.text(A).unwrap_or_default()));
            }
            passes(tine, 30 * SECOND);
            told.borrow_mut().file = tine.env.text(A).unwrap_or_default();
            let heard = tine.heard.len();
            tine.takes(Message::KeptTexts { sender: row.me });
            passes(tine, 5 * SECOND);
            for (_, news) in &tine.heard[heard..] {
                if let News::Kept(all) = news {
                    told.borrow_mut().kept = all.iter().map(|k| k.text.clone()).collect();
                }
            }
            closes(tine);
        },
    );
    day.take()
}

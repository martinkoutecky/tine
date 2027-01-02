//! Random days: we type; three programs write, each from the file as it is or from the copy it read before. Every word is a
//! word of its own, so one that stands twice or is gone can be seen. How many days may have one twice stands here as it was
//! measured; no word typed here may be lost. `RUNS=3000 FROM=1` makes more days, `STEPS=4` shorter ones, `SHOWS=21,648` tells
//! these days step by step.
use authority::{Message, News, OfCore, Spot, Type, UndoWhich, What};
use std::collections::BTreeSet;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";

/// In 1,000 days: with a word twice, and with one typed here twice. 6 to 11 and 2 to 3 were counted on 3,000 each.
const TWICE: u64 = 11;
const TYPED_TWICE: u64 = 4;

/// `a1` to `a6`; `t`, `n`, `m`, `e` with the number of the step from 11 on. They are much alike; the others are as in life.
fn named(word: &str, is_of_life: bool) -> String {
    let (kind, number) = word.split_at(1);
    let number: usize = number.parse().unwrap();
    let at = "tnme".find(kind).map_or(number - 1, |kind| 6 + kind + 4 * (number - 11));
    if is_of_life { sim_signs::word(at) } else { format!("{word}{}", sim_signs::sample(0)) }
}
fn words(text: &str) -> Vec<String> {
    text.split_ascii_whitespace().filter(|w| *w != "-").map(str::to_owned).collect()
}
fn twice(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    words(text).into_iter().filter(|w| !seen.insert(w.clone())).collect()
}
fn lines(text: &str) -> Vec<(usize, String)> {
    let line = |l: &str| {
        let text = l.trim_start_matches('\t');
        (l.len() - text.len(), text.trim_start_matches('-').trim().to_owned())
    };
    text.lines().map(line).collect()
}
fn written(lines: &[(usize, String)]) -> String {
    lines.iter().map(|(d, t)| format!("{}- {t}\n", "\t".repeat(*d))).collect()
}

#[derive(Default)]
struct Day {
    story: Vec<String>,
    typed: BTreeSet<String>,
    removed: BTreeSet<String>,
    file: String,
    kept: Vec<String>,
    /// Words that went when another program wrote, though no text of the file had ever had them.
    unread: BTreeSet<String>,
    /// How many such words stood on the page then, each time.
    unsaved: u64,
}

#[test]
fn days_with_words_that_are_alike() {
    days(false);
}

#[test]
fn days_with_words_as_in_life() {
    days(true);
}

fn env(name: &str, or: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or)
}

/// He types, takes back and does again, and the others write before it is saved. Counted, not judged: how often a word goes that no
/// text of the file has ever had, so that nobody can have taken it away.
#[test]
fn days_in_a_hurry() {
    let (from, runs, steps) = (env("FROM", 1), env("RUNS", 200), env("STEPS", 9));
    let (mut without_a_trace, mut kept, mut unsaved) = (Vec::new(), Vec::new(), 0);
    for seed in from..from + runs {
        let day = a_day(seed, steps, false, true);
        unsaved += day.unsaved;
        let there = [words(&day.file), day.kept.iter().flat_map(|k| words(k)).collect()].concat();
        let (is_there, gone): (Vec<&String>, Vec<&String>) = day.unread.iter().partition(|w| there.contains(w));
        if !gone.is_empty() {
            if without_a_trace.len() < 3 {
                println!("day {seed}, gone {gone:?}\n{}\nkept {:?}", day.story.join("\n"), day.kept);
            }
            without_a_trace.push(seed);
        }
        if !is_there.is_empty() {
            kept.push(seed);
        }
    }
    println!("{runs} days in a hurry, {unsaved} times a word was in no file yet when another program wrote");
    assert!(unsaved > runs / 2, "these days are not in a hurry");
    println!(
        "a word that no file had went when another program wrote, and is nowhere: {}: {without_a_trace:?}",
        without_a_trace.len()
    );
    println!("and is kept, or on the page again at the end: {}: {kept:?}", kept.len());
}

fn days(is_of_life: bool) {
    let (from, runs, steps) = (env("FROM", 1), env("RUNS", 200), env("STEPS", 9).min(9));
    let shows = std::env::var("SHOWS").unwrap_or_default();
    let shows: Vec<u64> = shows.split(',').filter_map(|s| s.parse().ok()).collect();
    let (mut with_twice, mut with_typed, mut with_lost) = (Vec::new(), Vec::new(), Vec::new());
    for seed in from..from + runs {
        let day = a_day(seed, steps, is_of_life, false);
        let twice = twice(&day.file);
        let there = [words(&day.file), day.kept.iter().flat_map(|k| words(k)).collect()].concat();
        if shows.contains(&seed) {
            println!("day {seed}, twice {twice:?}\n{}\nkept {:?}", day.story.join("\n"), day.kept);
        }
        if twice.iter().any(|w| day.typed.contains(w)) {
            with_typed.push(seed);
        }
        if !twice.is_empty() {
            with_twice.push(seed);
        }
        if day.typed.iter().any(|w| !there.contains(w) && !day.removed.contains(w)) {
            with_lost.push(seed);
        }
    }
    println!("{runs} days, a word twice {}: {with_twice:?}", with_twice.len());
    println!("one typed here twice {}: {with_typed:?}, lost {}: {with_lost:?}", with_typed.len(), with_lost.len());
    // in a few days there may be some more by chance
    let most = |of_thousand: u64| (runs * of_thousand).div_ceil(1000) as usize + 4;
    assert!(with_lost.is_empty(), "words typed here are lost: {with_lost:?}");
    assert!(with_twice.len() <= most(TWICE), "a word stands twice: {with_twice:?}");
    assert!(with_typed.len() <= most(TYPED_TWICE), "a word typed here stands twice: {with_typed:?}");
}

fn a_day(seed: u64, steps: u64, is_of_life: bool, in_a_hurry: bool) -> Day {
    let named = move |word: &str| named(word, is_of_life);
    let first: String = ["a1 a2", "a3 a4", "a5 a6"]
        .map(|l| format!("- {}\n", l.split(' ').map(named).collect::<Vec<_>>().join(" ")))
        .concat();
    let day = std::rc::Rc::new(std::cell::RefCell::new(Day::default()));
    let told = day.clone();
    lives_with(
        &[("pages/a.md", &first.clone())],
        |_| {},
        move |tine: &mut Tine| {
            let chance = std::cell::Cell::new(0_u64);
            let one_of = |n: usize| {
                let mut chance_now = chance.get();
                chance_now = chance_now.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                chance.set(chance_now);
                ((chance_now >> 33) % n as u64) as usize
            };
            let mut row = Row::of(tine);
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            let mut copies = vec![first.clone(); 3];
            let mut next = 10;
            let mut read: BTreeSet<String> = words(&first).into_iter().collect();
            for step in 0..steps {
                // each step has its own chance, so that two trees can be compared step by step
                chance.set((seed * 1000 + step).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                next += 1;
                let soon = || Duration::from_millis([0, 200, 600, 1500][one_of(4)]);
                if in_a_hurry && !told.borrow().typed.is_empty() && one_of(4) == 0 {
                    let does = if one_of(3) == 0 { OfCore::Redo } else { OfCore::Undo };
                    let wish = row.wishes(tine, What::OfCore(does(UndoWhich::default())));
                    row.until_done(tine, wish);
                    told.borrow_mut().story.push(format!("Undo or Redo; the page: {:?}", text(tine, "a")));
                    passes(tine, soon());
                    continue;
                }
                let mut page_was = Vec::new();
                let what = if in_a_hurry { one_of(3) } else { one_of(5) };
                if what == 0 || told.borrow().typed.is_empty() {
                    let page = page(tine, "a");
                    let blocks: Vec<_> = page.blocks().collect();
                    if blocks.is_empty() {
                        continue;
                    }
                    let block = blocks[one_of(blocks.len())];
                    let spot = Spot { page: page.id, block: block.id, behind: block.behind(block.text().len()) };
                    let word = named(&format!("t{next}"));
                    let wish = row.wishes(tine, What::Type(Type { spot, text: format!(" {word}"), instead_of: None }));
                    row.until_done(tine, wish);
                    told.borrow_mut().typed.insert(word.clone());
                    told.borrow_mut().story.push(format!("Tine types {word}"));
                    if in_a_hurry {
                        passes(tine, soon());
                        continue;
                    }
                } else {
                    let who = one_of(3);
                    let reads = one_of(2) == 0;
                    if reads {
                        copies[who] = tine.env.text(A).unwrap_or_default();
                    }
                    let mut l = lines(&copies[who]);
                    let mut did = "saves unchanged".to_owned();
                    let n = l.len();
                    match one_of(9) {
                        0..=2 => {
                            let at = one_of(n + 1);
                            let depth = if at == 0 { 0 } else { l[at - 1].0 + usize::from(one_of(4) == 0) };
                            l.insert(
                                at,
                                (
                                    depth.min(2),
                                    format!("{} {}", named(&format!("n{next}")), named(&format!("m{next}"))),
                                ),
                            );
                            did = format!("adds `{}`", l[at].1);
                        }
                        3 if n > 1 => {
                            let at = one_of(n);
                            told.borrow_mut().removed.extend(words(&l[at].1));
                            did = format!("deletes `{}`", l[at].1);
                            l.remove(at);
                        }
                        4 if n > 0 => {
                            let at = one_of(n);
                            let mut w: Vec<String> = l[at].1.split_ascii_whitespace().map(str::to_owned).collect();
                            if !w.is_empty() {
                                let i = one_of(w.len());
                                told.borrow_mut().removed.insert(w[i].clone());
                                let was = w[i].clone();
                                w[i] = named(&format!("e{next}"));
                                did = format!("changes {was} to {}", w[i]);
                                l[at].1 = w.join(" ");
                            }
                        }
                        5 if n > 0 => {
                            let at = one_of(n);
                            let w: Vec<&str> = l[at].1.split_ascii_whitespace().collect();
                            if w.len() > 1 {
                                let cut = 1 + one_of(w.len() - 1);
                                let (a, b) = (w[..cut].join(" "), w[cut..].join(" "));
                                did = format!("splits `{a}` | `{b}`");
                                l[at].1 = a;
                                let depth = l[at].0;
                                l.insert(at + 1, (depth, b));
                            }
                        }
                        6 if n > 1 => {
                            let at = one_of(n - 1);
                            let below = l.remove(at + 1).1;
                            did = format!("joins `{}` + `{below}`", l[at].1);
                            l[at].1 = format!("{} {below}", l[at].1);
                        }
                        7 if n > 1 => {
                            let at = 1 + one_of(n - 1);
                            l[at].0 = if l[at].0 == 0 { 1 } else { 0 };
                            did = format!("indents `{}`", l[at].1);
                        }
                        _ => {}
                    }
                    read.extend(words(&tine.env.text(A).unwrap_or_default()));
                    page_was = words(&text(tine, "a"));
                    let text = written(&l);
                    read.extend(words(&text));
                    copies[who] = text.clone();
                    tine.env.put(A, &text);
                    let read = if reads { "reads, " } else { "from its copy " };
                    told.borrow_mut().story.push(format!("program {who} {read}{did}: {text:?}"));
                }
                passes(tine, Duration::from_secs(6 + one_of(10) as u64));
                let page_is = words(&text(tine, "a"));
                told.borrow_mut().unsaved += page_was.iter().filter(|w| !read.contains(*w)).count() as u64;
                let unread = page_was.into_iter().filter(|w| !read.contains(w) && !page_is.contains(w));
                told.borrow_mut().unread.extend(unread);
                told.borrow_mut().story.push(format!("    file {:?}", tine.env.text(A).unwrap_or_default()));
            }
            passes(tine, 30 * SECOND);
            told.borrow_mut().file = tine.env.text(A).unwrap_or_default();
            let before = tine.heard.len();
            tine.takes(Message::KeptTexts { sender: row.me });
            passes(tine, 5 * SECOND);
            for (_, news) in &tine.heard[before..] {
                if let News::Kept(all) = news {
                    told.borrow_mut().kept = all.iter().map(|k| k.text.clone()).collect();
                }
            }
            closes(tine);
        },
    );
    day.take()
}

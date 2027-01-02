//! Days typed letter by letter, so that programs read in the middle of a word. We type; three programs write, each from the file
//! as it is or from the copy it read before. Every word is a word of its own, so a word twice, gone, or glued to another can be seen.
//! Which copy a program had read is a guess (design/foreign-simple): a line twice is a rate with a bar. This test decided on
//! 31 December against a simpler rule that was as good on ordinary days (660 of 1,000 days with something twice, ours 60).
//! `RUNS=1000 FROM=1` makes more days, `SHOWS=3,8` tells these step by step, `UNDOS=2` takes back at the end.
use authority::{Message, News, Spot, Type, What};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";
/// In 100 days: with something twice. 6 were counted on 1,000 days.
const TWICE: u64 = 12;

fn named(writer: char, n: usize) -> String {
    format!("{writer}{n}{}", sim_signs::token(n))
}

fn words(text: &str) -> Vec<String> {
    text.split_ascii_whitespace().filter(|w| *w != "-").map(str::to_owned).collect()
}
fn twice(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    words(text).into_iter().filter(|w| !seen.insert(w.clone())).collect()
}
fn lines(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .map(|l| {
            (
                l.len() - l.trim_start_matches('\t').len(),
                l.trim_start_matches('\t').trim_start_matches('-').trim().to_owned(),
            )
        })
        .collect()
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
    junk: BTreeSet<String>,
    halves: BTreeSet<String>,
    after_undo: Vec<String>,
}

#[test]
fn days() {
    let env = |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (from, runs, undos) = (env("FROM", 1), env("RUNS", 200), env("UNDOS", 0));
    let steps = env("STEPS", 24);
    let shows: Vec<u64> =
        std::env::var("SHOWS").unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
    let mut halved = 0;
    let (mut with_twice, mut lost_ones, mut glued) = (Vec::new(), Vec::new(), Vec::new());
    for seed in from..from + runs {
        let day = std::rc::Rc::new(std::cell::RefCell::new(Day::default()));
        let told = day.clone();
        let first: String = [1, 3, 5].map(|i| format!("- {} {}\n", named('a', i), named('a', i + 1))).concat();
        lives_with(
            &[("pages/a.md", &first.clone())],
            |_| {},
            move |tine: &mut Tine| {
                let chance = std::cell::Cell::new(0_u64);
                let one_of = |n: usize| {
                    let mut chance_now = chance.get();
                    chance_now =
                        chance_now.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    chance.set(chance_now);
                    ((chance_now >> 33) % n as u64) as usize
                };
                let mut row = Row::of(tine);
                tine.until(|t| !t.authority.snapshot().reading);
                passes(tine, 5 * SECOND);
                // Count only words and partial words actually written, even for long days.
                let mut known: BTreeSet<String> = words(&first).into_iter().collect();
                let mut beginnings = BTreeMap::<String, String>::new();
                let mut copies = vec![first.clone(); 3];
                let mut next = 10;
                // the word under the fingers: its block, what of it stands, and what is still to come
                let mut pending: Option<(rules::BlockId, String, Vec<String>)> = None;
                for step in 0..steps {
                    // each step has its own chance, so that two trees can be compared step by step
                    chance.set((seed * 1000 + step).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    next += 1;
                    let what = one_of(5);
                    if what <= 1 || step == 0 {
                        let page = page(tine, "a");
                        let blocks: Vec<_> = page.blocks().collect();
                        if blocks.is_empty() {
                            continue;
                        }
                        // on, behind the half word, if it still stands as we left it
                        let on = pending.take().and_then(|(id, so_far, rest)| {
                            let block = blocks.iter().find(|b| b.id == id)?;
                            let text = block.text();
                            let at = text.match_indices(&so_far).find(|(i, m)| {
                                (*i == 0 || text[..*i].ends_with(' '))
                                    && !text[i + m.len()..].starts_with(|c: char| c != ' ')
                            })?;
                            Some((*block, at.0 + so_far.len(), so_far, rest))
                        });
                        let (block, at, so_far, mut rest) = on.unwrap_or_else(|| {
                            let block = blocks[one_of(blocks.len())];
                            let parts = vec![format!("t{next}"), sim_signs::token(next).to_owned(), format!("{next}")];
                            (block, block.text().len(), String::new(), parts)
                        });
                        let part = rest.remove(0);
                        let spot = Spot { page: page.id, block: block.id, behind: block.behind(at) };
                        let typed = if so_far.is_empty() { format!(" {part}") } else { part.clone() };
                        let wish = row.wishes(tine, What::Type(Type { spot, text: typed, instead_of: None }));
                        row.until_done(tine, wish);
                        let word = format!("{so_far}{part}");
                        known.insert(word.clone());
                        if !so_far.is_empty() {
                            let first = beginnings.get(&so_far).cloned().unwrap_or(so_far);
                            beginnings.insert(word.clone(), first);
                        }
                        told.borrow_mut().story.push(format!("Tine types {part:?} -> {word}"));
                        if rest.is_empty() {
                            told.borrow_mut().typed.insert(word);
                        } else {
                            pending = Some((block.id, word, rest));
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
                                let (a, b) = (named('n', next), named('m', next));
                                l.insert(at, (depth.min(2), format!("{a} {b}")));
                                did = format!("adds {a} {b}");
                                known.extend([a, b]);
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
                                    let new = named('e', next);
                                    did = format!("changes {} to {new}", w[i]);
                                    known.insert(new.clone());
                                    w[i] = new;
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
                        let text = written(&l);
                        copies[who] = text.clone();
                        tine.env.put(A, &text);
                        let read = if reads { "reads, " } else { "from its copy " };
                        told.borrow_mut().story.push(format!("program {who} {read}{did}: {text:?}"));
                    }
                    let wait = 1 + one_of(10) as u64;
                    passes(tine, Duration::from_secs(wait));
                    if std::env::var("SHOWS").is_ok() {
                        let now: Vec<String> = page(tine, "a")
                            .blocks()
                            .map(|b| format!("{}{}", "  ".repeat(usize::from(b.depth)), b.text()))
                            .collect();
                        told.borrow_mut().story.push(format!("    after {wait} s the page: {now:?}"));
                    }
                    let now = tine.env.text(A).unwrap_or_default();
                    let here: BTreeSet<_> = words(&now).into_iter().collect();
                    told.borrow_mut().junk.extend(here.difference(&known).cloned());
                    let parts = here.iter().filter_map(|word| beginnings.get(word));
                    told.borrow_mut().halves.extend(parts.filter(|part| here.contains(*part)).cloned());
                    told.borrow_mut().story.push(format!("    file {now:?}"));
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
                for _ in 0..undos {
                    let wish = row.wishes(tine, undo());
                    row.until_done(tine, wish);
                    passes(tine, 6 * SECOND);
                    let now = tine.env.text(A).unwrap_or_default();
                    told.borrow_mut().after_undo.push(now);
                }
                closes(tine);
            },
        );
        let day = day.take();
        let there: BTreeSet<String> = words(&day.file).into_iter().collect();
        let kept: BTreeSet<String> = day.kept.iter().flat_map(|k| words(k)).collect();
        let lost: Vec<&String> = day
            .typed
            .iter()
            .filter(|w| !there.contains(*w) && !kept.contains(*w) && !day.removed.contains(*w))
            .collect();
        if !lost.is_empty() {
            lost_ones.push((seed, format!("{lost:?}")));
        }
        if !day.junk.is_empty() {
            glued.push((seed, format!("{:?}", day.junk)));
        }
        if !twice(&day.file).is_empty() {
            with_twice.push(seed);
        }
        if !day.halves.is_empty() {
            halved += 1;
        }
        if shows.contains(&seed) {
            println!("{}", day.story.join("\n"));
            println!("kept {:?}\nafter undo {:#?}", day.kept, day.after_undo);
        }
    }
    println!(
        "{runs} days: something twice {} {with_twice:?}, a half word beside the whole one {halved}",
        with_twice.len()
    );
    assert!(lost_ones.is_empty(), "typed, neither there nor kept: {lost_ones:?}");
    assert!(glued.is_empty(), "words that nobody wrote: {glued:?}");
    assert!(
        with_twice.len() as u64 * 100 <= runs * TWICE,
        "{} of {runs} days with something twice: {with_twice:?}",
        with_twice.len()
    );
}

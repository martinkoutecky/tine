//! Another program changes a page, takes a block away and puts the first text back, while nobody writes in Tine: the file stays as it wrote it.
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const SECOND: Duration = Duration::from_secs(1);
const A: &str = "/graph/pages/a.md";

fn stays(texts: &'static [&'static str]) -> Option<String> {
    let last = std::rc::Rc::new(std::cell::RefCell::new(None));
    let found = last.clone();
    lives_with(
        &[("pages/a.md", texts[0])],
        |_| {},
        move |tine| {
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            for text in &texts[1..] {
                tine.env.put(A, text);
                passes(tine, 6 * SECOND);
            }
            passes(tine, 30 * SECOND);
            *found.borrow_mut() = tine.env.text(A);
            closes(tine);
        },
    );
    last.take()
}

#[test]
fn the_first_text_comes_back() {
    let first = "- alpha target with **bold**\n\t- child\n- other\n";
    let texts: &[&str] = &[first, "- ALPHA changed, (so) with **bold**\n\t- child\n- other\n", "- other\n", first];
    let texts: &'static [&'static str] = Box::leak(texts.to_vec().into_boxed_slice());
    assert_eq!(stays(texts).as_deref(), Some(first));
}

#[test]
fn a_text_between_the_two_comes_back() {
    let between = "- ALPHA changed, (so) with **bold**\n\t- child\n- other\n";
    let first = "- alpha target with **bold**\n\t- child\n- other\n";
    let third = "- alpha target changed with **bold**\n\t- child\n- other\n";
    for last in [first, between, third] {
        let texts = vec![first, between, "- other\n", last].leak();
        assert_eq!(stays(texts).as_deref(), Some(last));
    }
}

/// As two branches of Git, back and forth.
#[test]
fn whatever_came_before_the_last_text_stands() {
    let a = "- alpha target with **bold**\n\t- child\n- other\n";
    let b = "- ALPHA changed, (so) with **bold**\n\t- child\n- other\n";
    let texts = [a, b, "- other\n", "- alpha target changed with **bold**\n- other\n"];
    // each row of up to six of them in which none follows itself
    let mut rows: Vec<Vec<&'static str>> = vec![vec![a]];
    for _ in 0..5 {
        let longer = rows.iter().flat_map(|row| {
            let next = texts.iter().filter(|t| *t != row.last().unwrap());
            next.map(|t| row.iter().chain([t]).copied().collect::<Vec<_>>()).collect::<Vec<_>>()
        });
        rows = longer.collect();
        for row in &rows {
            let last = *row.last().unwrap();
            assert_eq!(stays(row.clone().leak()).as_deref(), Some(last), "{row:#?}");
        }
    }
}

fn types_and_is_done(tine: &mut Tine, row: &mut Row, words: &str) {
    let what = types(tine, "a", words);
    let wish = row.wishes(tine, what);
    row.until_done(tine, wish);
}

/// The same, and between two of them somebody writes in Tine, in the last block; the other program has not seen it, or takes it along.
#[test]
fn no_line_is_put_together_from_two() {
    const A: &str = "- alpha target with **bold**\n\t- child\n- other\n";
    const B: &str = "- ALPHA changed, (so) with **bold**\n\t- child\n- other\n";
    let texts = [A, B, "- other\n"];
    let mut wrong = Vec::new();
    for n in 0..3_u32.pow(4) * 4 * 2 {
        let (mut left, typed_after, takes_along) = (n / 8, (n / 2 % 4) as usize, n % 2 == 1);
        let row: Vec<&'static str> = std::iter::repeat_with(|| {
            let text = texts[left as usize % 3];
            left /= 3;
            text
        })
        .take(4)
        .collect();
        let last = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (found, texts) = (last.clone(), row.clone());
        lives_with(
            &[("pages/a.md", A)],
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                tine.until(|t| !t.authority.snapshot().reading);
                passes(tine, 5 * SECOND);
                for (i, text) in texts.iter().enumerate() {
                    let is_seen = takes_along && i > typed_after;
                    let text = if is_seen { text.replace("other", "other mine") } else { (*text).to_owned() };
                    tine.env.put("/graph/pages/a.md", &text);
                    passes(tine, 6 * SECOND);
                    if i == typed_after {
                        types_and_is_done(tine, &mut row, " mine");
                        passes(tine, 6 * SECOND);
                    }
                }
                passes(tine, 30 * SECOND);
                *found.borrow_mut() = tine.env.text("/graph/pages/a.md");
                closes(tine);
            },
        );
        let file = last.take().unwrap_or_default();
        let is_known =
            |line: &str| A.lines().chain(B.lines()).any(|l| l.trim() == line.trim()) || line == "- other mine";
        if !file.lines().all(is_known) {
            wrong.push(format!("{row:?}, typed after {typed_after}, takes along {takes_along}: {file:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong[..wrong.len().min(6)].join("\n"));
}

/// Other programs switch single lines to and fro in the file as it is, and somebody types in another line all the while.
#[test]
fn lines_that_are_switched_while_somebody_types_do_not_mix() {
    switched(false);
}

/// And they take lines out, and put them back at the top.
#[test]
fn nor_when_lines_are_taken_out_too() {
    switched(true);
}

fn switched(are_taken_out: bool) {
    const PAIRS: [(&str, &str); 3] = [
        ("red apple tree", "blue apple hill"),
        ("call the bank today", "write the bank on Monday"),
        ("first of all", "last of all things"),
    ];
    let first = "- red apple tree\n- call the bank today\n- first of all\n- mine here\n";
    let mut wrong = Vec::new();
    let from = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1_u64);
    let runs = std::env::var("RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(60_u64);
    for seed in from..from + runs {
        let story = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let told = story.clone();
        lives_with(
            &[("pages/a.md", first)],
            |_| {},
            move |tine| {
                let mut chance = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let mut one_of = |n: u64| {
                    chance = chance.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    (chance >> 33) % n
                };
                let mut row = Row::of(tine);
                tine.until(|t| !t.authority.snapshot().reading);
                passes(tine, 5 * SECOND);
                let mut read_before = String::new();
                for step in 0..24 {
                    if one_of(2) == 0 {
                        types_and_is_done(tine, &mut row, &format!(" me{}", sim_signs::word(step)));
                        told.borrow_mut().push(format!("typed me{}", sim_signs::word(step)));
                    } else {
                        let now = tine.env.text(A).unwrap_or_default();
                        let is_late = are_taken_out && one_of(4) == 0;
                        let text = if is_late { std::mem::take(&mut read_before) } else { now.clone() };
                        let text = if text.is_empty() { now.clone() } else { text };
                        read_before = now;
                        let (a, b) = PAIRS[usize::try_from(one_of(3)).unwrap()];
                        let out = text.replace(&format!("- {a}\n"), "").replace(&format!("- {b}\n"), "");
                        let text = match (text.contains(a), out == text) {
                            (_, true) => format!("- {}\n{text}", if one_of(2) == 0 { a } else { b }),
                            _ if are_taken_out && one_of(3) == 0 => out,
                            (true, _) => text.replace(a, b),
                            _ => text.replace(b, a),
                        };
                        tine.env.put(A, &text);
                        told.borrow_mut().push(format!("{}{text}", if is_late { "(late)\n" } else { "" }));
                    }
                    passes(tine, Duration::from_millis(200 * one_of(12)));
                    told.borrow_mut().push(format!("    file: {:?}", tine.env.text(A).unwrap_or_default()));
                }
                passes(tine, 30 * SECOND);
                told.borrow_mut().push(tine.env.text(A).unwrap_or_default());
                closes(tine);
            },
        );
        let story = story.take();
        let is_known = |line: &str| {
            let line = line.trim_start_matches("- ");
            line.starts_with("mine here") || PAIRS.iter().any(|(a, b)| line == *a || line == *b)
        };
        let file = story.last().cloned().unwrap_or_default();
        if (!are_taken_out && file.lines().count() != 4) || !file.lines().all(is_known) {
            let at = story.iter().position(|s| {
                s.strip_prefix("    file: ")
                    .is_some_and(|f| f.replace('"', "").split("\\n").filter(|l| !l.is_empty()).any(|l| !is_known(l)))
            });
            let at = at.unwrap_or(story.len() - 1);
            wrong.push(format!(
                "seed {seed}, step {}:\n{}\n=> {file:?}",
                at / 2,
                story[at.saturating_sub(9)..=at].join("\n")
            ));
        }
    }
    assert!(wrong.is_empty(), "{} wrong of {runs}\n{}", wrong.len(), wrong[..wrong.len().min(3)].join("\n\n"));
}

/// Somebody types, others write their texts one after the other. Gives the file, and how many bytes each text in the history has.
fn others_write(texts: &'static [&'static str]) -> (String, Vec<u64>) {
    let last = std::rc::Rc::new(std::cell::RefCell::new(None));
    let found = last.clone();
    lives_with(
        &[("pages/a.md", "- one\n- two\n")],
        |_| {},
        move |tine| {
            let mut row = Row::of(tine);
            tine.until(|t| !t.authority.snapshot().reading);
            passes(tine, 5 * SECOND);
            types_and_is_done(tine, &mut row, " mine");
            passes(tine, 8 * SECOND);
            for text in texts {
                tine.env.put(A, text);
                passes(tine, 20 * SECOND);
            }
            let (page, before) = (page(tine, "a").id, tine.heard.len());
            tine.takes(authority::Message::OldTexts { sender: row.me, page });
            passes(tine, 10 * SECOND);
            let had = tine.heard[before..].iter().find_map(|(_, news)| match news {
                authority::News::OldTexts { texts, .. } => Some(texts.iter().map(|t| t.bytes).collect()),
                _ => None,
            });
            *found.borrow_mut() = Some((tine.env.text(A).unwrap(), had.unwrap()));
            closes(tine);
        },
    );
    last.take().unwrap()
}

/// Two others each add a line, and then an agent saves that had read the text before both: it does not know the first of them, also
/// if its own line has words of it. (The second is taken away by the next text of a file, whoever writes it.)
#[test]
fn a_line_of_another_writer_stays_when_an_older_copy_comes() {
    let (file, _) = others_write(&[
        "- one\n- two mine\n- call the roofer\n",
        "- one\n- two mine\n- call the roofer\n- seen\n",
        "- one\n- two mine\n- ok\n",
    ]);
    assert_eq!(file, "- one\n- two mine\n- call the roofer\n- ok\n");
    let (file, _) = others_write(&[
        "- call the roofer\n- one\n- two mine\n",
        "- call the roofer\n- one\n- two mine\n- seen\n",
        "- one\n- two mine\n- call the bank\n",
    ]);
    assert_eq!(file, "- call the roofer\n- one\n- two mine\n- call the bank\n");
}

/// The older copy itself, word for word, is a going back, as with Git: the page is it, and what the others wrote is in the history.
#[test]
fn what_others_wrote_over_each_other_stands_in_the_history() {
    const FIRST: &str = "- one\n- two mine\n- call the roofer\n";
    let (file, had) = others_write(&[FIRST, "- one\n- two mine\n- call the roofer\n- seen\n", "- one\n- two mine\n"]);
    assert_eq!(file, "- one\n- two mine\n");
    assert!(had.contains(&(FIRST.len() as u64)) && had.contains(&(FIRST.len() as u64 + 7)), "{had:?}");
}

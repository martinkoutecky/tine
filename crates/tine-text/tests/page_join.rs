//! `tine_text::page_join` on page pairs made by the thousand, each held
//! against rules about its words.

use crate::page_cases::{read, write, Case, Words};
use std::collections::HashSet;
use tine_text::doc::{DocBlock, Document};
use tine_text::page_join::{join_pages, same_but_layout};

/// Whether two texts share half their words.
fn half(a: &str, b: &str) -> bool {
    let [a, b] = [a, b].map(|text| -> Vec<_> {
        let text = ["TODO ", "DONE "]
            .iter()
            .find_map(|state| text.strip_prefix(state))
            .unwrap_or(text);
        let words = text.split(|c: char| !c.is_alphanumeric());
        words.filter(|word| !word.is_empty()).collect()
    });
    let shared = a.iter().filter(|word| b.contains(word)).count();
    2 * shared >= a.len().max(b.len())
}

macro_rules! must {
    ($holds:expr, $($why:tt)+) => {
        if !$holds {
            return Err(format!($($why)+));
        }
    };
}

/// What must be true of any joined page.
fn check(before: &Document, mine: &Document, theirs: &Document) -> Result<bool, String> {
    let joined = join_pages(before, mine, theirs);
    let page = &joined.page;
    let back = read(&write(page), page.org);
    must!(
        same_but_layout(&back, page),
        "it does not read back as it is"
    );
    let [was, a, b, now] = [before, mine, theirs, page].map(Words::of);
    let asks = joined.before.is_some();
    must!(asks || now.1.is_empty(), "{:?} stand twice", now.1);
    // Against `left` the file differs in what is asked about and in nothing else.
    let left = joined.before.as_ref().map(Words::of);
    let left = left.as_ref().unwrap_or(&b);
    for word in a.0.keys().filter(|word| !was.has(word)) {
        must!(now.has(word), "{word}, written here, is gone");
    }
    for word in b.0.keys().filter(|word| !was.has(word)) {
        let shown = asks && !left.has(word);
        must!(
            now.has(word) != shown || a.has(word),
            "{word}, written there, is gone or not asked about"
        );
    }
    for word in was.0.keys() {
        match (a.has(word), b.has(word)) {
            (true, true) => must!(now.has(word), "{word} is gone"),
            (false, false) => must!(!now.has(word), "{word} is back"),
            // Written in here and removed there: it asks, or it stays with that.
            (true, false) if a.0[word].2 != was.0[word].2 => {}
            (true, false) => must!(
                now.has(word) == (asks && left.has(word)),
                "{word}: removed there"
            ),
            // Little was left of the block there: it is another one.
            (false, true) if !half(&was.0[word].2, &b.0[word].2) => {}
            (false, true) => must!(!now.has(word), "{word}, removed here, is back"),
        }
    }
    // A word stands with the words its writer put it with, and under them.
    if !asks {
        for (side, other) in [(&a, &b), (&b, &a)] {
            for (word, (block, over, _)) in side.0.iter().filter(|(word, _)| !was.has(word)) {
                let left = |words: &HashSet<String>| -> HashSet<String> {
                    let gone = |w: &&String| !was.has(w) || (side.has(w) && other.has(w));
                    words.iter().filter(gone).cloned().collect()
                };
                let (block_now, over_now, _) = &now.0[word];
                must!(
                    left(block).is_subset(block_now),
                    "{word} is in another block"
                );
                // The other side may have put this block under another one.
                let stays = |w: &&String| was.has(w) && other.has(w);
                let there = block.iter().find(stays).map(|w| &other.0[w].1);
                let mut writers = [Some(over), there].into_iter().flatten();
                let under = writers.any(|over| left(over).is_subset(over_now));
                must!(under || block.len() == 1, "{word} is under another block");
            }
        }
    }
    // Killed after the save, before its record went: the same two sides again,
    // one of them in the file. (Which of two equal or empty blocks one side
    // added and the other removed, no one can say.)
    let equal = |page: &Document| {
        let mut seen = HashSet::from([String::new()]);
        !crate::page_cases::rows(page)
            .into_iter()
            .all(|(_, text)| seen.insert(text.trim_end().to_owned()))
    };
    if !asks && ![before, mine, theirs].into_iter().any(equal) {
        let again = join_pages(before, mine, page);
        // New blocks of both at one place may change places.
        let blocks = |page: &Document| {
            let rows = crate::page_cases::rows(page).into_iter();
            let mut rows: Vec<_> = rows.map(|(_, text)| text.trim_end().to_owned()).collect();
            rows.sort();
            rows
        };
        let same = blocks(&again.page) == blocks(page);
        must!(
            same || again.before.is_some(),
            "joined again:\n{}",
            write(&again.page)
        );
    }
    // A question stays one, or is joined, when the file changes again.
    if let Some(left) = joined.before.as_ref().filter(|left| *left != before) {
        check(&read(&write(left), left.org), page, theirs)?;
    }
    Ok(asks)
}

fn run(seed: u64) -> Result<bool, String> {
    let mut case = Case::new(seed % 3 == 0, seed);
    let before = case.page();
    let mine = case.change(&before, "m");
    let theirs = case.change(&before, "t");
    let pages = [before, mine, theirs].map(|rows| case.read(&rows));
    let [before, mine, theirs] = &pages;
    let sides = [(before, mine), (mine, before)];
    for (a, b) in sides {
        // One side alone is taken as it is.
        let alone = join_pages(before, a, b);
        must!(alone.before.is_none(), "one side alone asks");
        must!(same_but_layout(&alone.page, mine), "one side alone");
    }
    // Two blocks, a word in each: nothing to ask about.
    // Each keeps half its words, or it would be another block.
    let rows = case.page();
    let long = |at: &usize| Words::split(&rows[*at].1).len() > 3;
    let long: Vec<_> = (0..rows.len()).filter(long).collect();
    if let [at, .., other] = long[..] {
        let (mut mine, mut theirs) = (rows.clone(), rows.clone());
        case.words(&mut mine[at].1, "m");
        case.words(&mut theirs[other].1, "t");
        let [before, mine, theirs] = [&rows, &mine, &theirs].map(|rows| case.read(rows));
        must!(!check(&before, &mine, &theirs)?, "two blocks ask: {rows:?}");
    }
    check(before, mine, theirs)
}

#[test]
fn a_joined_page_keeps_every_word_where_it_was_written() {
    let long = std::env::var("TINE_JOIN_CASES").ok();
    let cases = long.map_or(3_000, |n| n.parse().unwrap());
    let (mut asked, mut failed, mut smallest) = (0, 0, None::<(usize, String)>);
    for seed in 1..=cases {
        match run(seed) {
            Ok(asks) => asked += u64::from(asks),
            Err(why) => {
                failed += 1;
                let shown = show(seed, &why);
                if smallest.as_ref().is_none_or(|old| shown.len() < old.0) {
                    smallest = Some((shown.len(), shown));
                }
            }
        }
    }
    println!("{cases} page pairs, {asked} asked");
    if let Some((_, shown)) = smallest {
        panic!("{failed} of {cases} page pairs; the smallest: {shown}");
    }
}

fn show(seed: u64, why: &str) -> String {
    let mut case = Case::new(seed % 3 == 0, seed);
    let before = case.page();
    let mine = case.change(&before, "m");
    let theirs = case.change(&before, "t");
    let pages = [before, mine, theirs].map(|rows| case.read(&rows));
    let joined = join_pages(&pages[0], &pages[1], &pages[2]);
    let text = |page: &Document| write(page);
    format!(
        "seed {seed}: {why}\nbefore\n{}\nmine\n{}\ntheirs\n{}\njoined\n{}\nasks from\n{}",
        text(&pages[0]),
        text(&pages[1]),
        text(&pages[2]),
        text(&joined.page),
        joined.before.as_ref().map_or("nothing".into(), text)
    )
}

/// `Some` the joined block, or `None` when it asks.
fn block(org: bool, [was, mine, theirs]: [&str; 3]) -> Option<String> {
    let page = |raw: &str| {
        let mut block = DocBlock::new(raw);
        block.set_org(org);
        Document {
            pre_block: None,
            roots: vec![block],
            org,
        }
    };
    let joined = join_pages(&page(was), &page(mine), &page(theirs));
    println!("{was:?} {mine:?} {theirs:?}");
    let swapped = join_pages(&page(was), &page(theirs), &page(mine));
    assert_eq!(joined.before.is_some(), swapped.before.is_some());
    assert_eq!(joined.page.roots.len(), 1);
    let text = joined.page.roots[0].raw().to_owned();
    joined.before.is_none().then_some(text)
}

#[test]
fn words_of_one_block_are_joined() {
    for (org, sides, want) in [
        (
            false,
            [
                "two at the end",
                "two at the end typed",
                "agent two at the end",
            ],
            "agent two at the end typed",
        ),
        (false, ["a, b, c", "x, b, c", "a, b, y"], "x, b, y"),
        (
            false,
            [
                "see [[Big Red Book]] now",
                "please see [[Big Red Book]] now",
                "see [[My Book]] now",
            ],
            "please see [[My Book]] now",
        ),
        (
            false,
            [
                "one\ntwo\nthree",
                "one mine\ntwo\nthree",
                "one\ntwo\nthree theirs",
            ],
            "one mine\ntwo\nthree theirs",
        ),
        (
            true,
            [
                "one *two* three",
                "zero one *two* three",
                "one *two* three four",
            ],
            "zero one *two* three four",
        ),
        (
            false,
            ["今日は晴れです", "昨日は晴れです", "今日は晴れでした"],
            "昨日は晴れでした",
        ),
    ] {
        assert_eq!(block(org, sides).as_deref(), Some(want), "{sides:?}");
    }
}

/// Every pair of changes of which something nobody wrote was made once.
#[test]
fn one_piece_changed_twice_asks() {
    let id = |n: u8| format!("(({n}4e1d5e8-2f61-4c1b-9a1e-0123456789a{n}))");
    let ids = [
        format!("see {}", id(6)),
        format!("see {}", id(7)),
        format!("see {}", id(8)),
    ];
    let ids = [ids[0].as_str(), ids[1].as_str(), ids[2].as_str()];
    for (org, sides) in [
        (
            false,
            ["[[Big Red Book]]", "[[Big]]", "[[My Big Red Book]]"],
        ),
        (true, ["[[Big Red Book]]", "[[Big]]", "[[My Big Red Book]]"]),
        (false, ids),
        (
            false,
            [
                "TODO write the report",
                "TODO [#B] write the report",
                "TODO [#A] write the report",
            ],
        ),
        (
            true,
            [
                "TODO write the report",
                "TODO [#B] write the report",
                "TODO [#A] write the report",
            ],
        ),
        (
            false,
            [
                "a one two three b",
                "a **one two** three b",
                "a one **two three** b",
            ],
        ),
        (
            true,
            [
                "a one two three b",
                "a *one two* three b",
                "a one *two three* b",
            ],
        ),
        (
            false,
            [
                "{{video url one}}",
                "{{youtube url one}}",
                "{{video url two}}",
            ],
        ),
        (
            false,
            [
                "[a b](http://c.d/e)",
                "[x b](http://c.d/e)",
                "[a b](http://c.d/y)",
            ],
        ),
        (
            false,
            ["call Ann today", "call Eve today", "call Bob today"],
        ),
        // Its state, priority, date or property on one side, anything on the other.
        (false, ["TODO call Ann", "DONE call Ann", "TODO call Bob"]),
        (true, ["TODO call Ann", "DONE call Ann", "TODO call Bob"]),
        (
            false,
            [
                "call\nSCHEDULED: <2026-07-01 Wed>",
                "call\nSCHEDULED: <2026-07-02 Thu>",
                "call Bob\nSCHEDULED: <2026-07-01 Wed>",
            ],
        ),
        (
            false,
            [
                "one two\nkind:: a",
                "one two\nkind:: b",
                "one three\nkind:: a",
            ],
        ),
        (
            true,
            [
                "one two\n:PROPERTIES:\n:kind: a\n:END:",
                "one two\n:PROPERTIES:\n:kind: b\n:END:",
                "one three\n:PROPERTIES:\n:kind: a\n:END:",
            ],
        ),
        (
            false,
            [
                "```\na b\nc d\n```",
                "```js\na b\nc d\n```",
                "```\na b\nc e\n```",
            ],
        ),
        (
            false,
            [
                "| a | b |\n|---|---|\n| c | d |",
                "| a |\n|---|\n| c |",
                "| a | b |\n|---|---|\n| c | x |",
            ],
        ),
    ] {
        assert_eq!(block(org, sides), None, "{sides:?}");
    }
}

#[test]
fn words_that_went_are_named_and_come_back_alone() {
    use tine_base::format::Format::Md;
    use tine_text::page_join::{join_files, words_that_went};
    let lost = |before, saved, now, back: &str| {
        let Some(lost) = words_that_went(Md, before, saved, now, true) else {
            assert_eq!(back, now);
            return vec![];
        };
        let (page, asks) = join_files(Md, &lost.before, saved, now);
        assert_eq!((page.trim_end(), asks), (back.trim_end(), None));
        lost.blocks
    };
    let page = "- a\n\t- b c\n";
    assert_eq!(lost("", page, "", page), ["a", "b c"]);
    let back = "- a x\n- b y\n";
    assert_eq!(
        lost("- a\n- b\n", "- a x\n- b\n", "- a\n- b y\n", back),
        ["a x"]
    );
    // Kept in its block, or as a whole elsewhere.
    let none = [""; 0];
    assert_eq!(
        lost("- a b\n", "- a b x\n", "- a b x y\n", "- a b x y\n"),
        none
    );
    assert_eq!(
        lost("- a\n", "- x\n- a\n", "- a\n- x\n", "- a\n- x\n"),
        none
    );
    // A new block that is there with another word: its writer had read it. Only
    // the one that is not there comes back.
    let (saved, now) = ("- a b c\n- d e\n", "- a b y\n");
    assert_eq!(lost("", saved, now, "- a b y\n- d e\n"), ["d e"]);
    // A word that stands elsewhere too went from its block.
    let (old, saved) = ("- x\n- a b\n", "- x\n- a b x\n");
    assert_eq!(lost(old, saved, old, saved), ["a b x"]);
}

//! `tine_text::page_join` on page pairs made by the thousand, each held
//! against rules about its words.

use crate::page_cases::{read, write, Case, Words};
use std::collections::HashSet;
use std::sync::Arc;
use tine_base::format::Format;
use tine_text::block_id::BlockId;
use tine_text::doc::{DocBlock, Document};
use tine_text::page_join::{join_files, words_that_went, Joined, Keyed};
use tine_text::page_texts::Texts;

/// Two texts made from a third, whose blocks nobody has the keys of.
fn join_texts(format: Format, texts: [&str; 3]) -> Joined {
    join(format, texts.map(|text| Keyed { text, page: None }))
}

fn join(format: Format, [before, mine, theirs]: [Keyed; 3]) -> Joined {
    let mut keys = 0;
    let mut new_key = || {
        keys += 1;
        BlockId::from(format!("key {keys}"))
    };
    join_files(format, before, mine, theirs, before, &[], &mut new_key)
}

fn number(blocks: &mut [DocBlock], next: &mut usize) {
    for block in blocks {
        *next += 1;
        block.uuid = format!("block {next}").into();
        number(&mut block.children, next);
    }
}

fn join_pages(before: &Document, mine: &Document, theirs: &Document) -> Joined {
    let texts = [before, mine, theirs].map(write);
    let format = [Format::Md, Format::Org][usize::from(before.org)];
    let keyed = |at: usize| {
        let page = [before, mine][at];
        let known = page
            .roots
            .first()
            .is_some_and(|block| !block.uuid.is_empty());
        let (text, page) = (&*texts[at], known.then_some(page));
        Keyed { text, page }
    };
    let (text, page) = (&*texts[2], None);
    join(format, [keyed(0), keyed(1), Keyed { text, page }])
}

fn same_but_layout(a: &Document, b: &Document) -> bool {
    let plain = |page: &Document| {
        let rows = crate::page_cases::rows(page).into_iter();
        let text = |text: String| {
            text.lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n")
        };
        rows.map(|(depth, raw)| (depth, text(raw.trim_end().into())))
            .collect::<Vec<_>>()
    };
    plain(a) == plain(b)
}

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
    let asks = joined.asks.is_some();
    must!(asks || now.1.is_empty(), "{:?} stand twice", now.1);
    // Against `left` the file differs in what is asked about and in nothing else.
    let left = joined.asks.as_ref().map(|asks| Words::of(&asks.page));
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
            // Moved and changed there: not found, so the page asks and shows it.
            (false, true) => must!(asks || !now.has(word), "{word}, removed here, is back"),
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
            same || again.asks.is_some(),
            "joined again:\n{}",
            write(&again.page)
        );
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
        must!(alone.asks.is_none(), "one side alone asks");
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
        let [mut before, mut mine, theirs] = [&rows, &mine, &theirs].map(|rows| case.read(rows));
        // The window says which block is which.
        for page in [&mut before, &mut mine] {
            number(&mut page.roots, &mut 0);
        }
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
        joined
            .asks
            .as_ref()
            .map_or("nothing".into(), |asks| text(&asks.page))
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
    assert_eq!(joined.asks.is_some(), swapped.asks.is_some());
    assert_eq!(joined.page.roots.len(), 1);
    let text = joined.page.roots[0].raw().to_owned();
    joined.asks.is_none().then_some(text)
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
    let md = Format::Md;
    let lost = |before, saved, now, back: &str| {
        let Some(lost) = words_that_went(md, before, saved, now) else {
            assert_eq!(back, now);
            return vec![];
        };
        let joined = join_texts(md, [&lost.before, saved, now]);
        match joined.asks {
            None => assert_eq!(joined.text.trim_end(), back.trim_end()),
            Some(_) => assert_eq!(back, "asks"),
        }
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
    // A new block that a program rewrote is named with the one that is not
    // there: putting them back asks, for both changed the first.
    let (was, saved) = ("- k\n", "- a b c\n- k\n- d e\n");
    let now = "- a b y\n- k\n";
    assert_eq!(lost(was, saved, now, "asks"), ["a b c", "d e"]);
    // A program's block is not named for the property names a user's has too.
    let names = |before, saved, now| words_that_went(Format::Org, before, saved, now);
    let props = |a, b, c| format!("* {a}\n:PROPERTIES:\n:kind: {b}\n:END:\n{c}\n");
    let (user, program) = (props("m1", "m2", "m3"), props("p1", "p2", "p3"));
    let named = names("* p1 p2 p3\n", &[user, program].concat(), "").unwrap();
    assert_eq!(named.words, ["m1 m2 m3"]);
    // A word that stands elsewhere too went from its block.
    let (old, saved) = ("- x\n- a b\n", "- x\n- a b x\n");
    assert_eq!(lost(old, saved, old, saved), ["a b x"]);
}

/// Typed text that was saved just before a crash is joined once more after it,
/// without keys. When a program moved or changed the new block meanwhile, it does
/// not stand there twice without a question.
#[test]
fn page_text_from_before_a_crash_is_not_doubled_unasked() {
    let was = "- one\n\t- a\n- two\n";
    let mine = "- one\n\t- a\n\t- typed here\n\t\t- below\n- two\n";
    let asks = |file: &str| {
        let mut key = || BlockId::from(uuid::Uuid::new_v4());
        let [was, mine, file] = [was, mine, file].map(|text| Keyed { text, page: None });
        join_files(Format::Md, was, mine, file, was, &[], &mut key)
            .asks
            .is_some()
    };
    assert!(!asks(mine));
    assert!(!asks("- one\n\t- a\n- two\n- theirs\n"));
    let moved = "- one\n- program\n\t- a\n\t- typed here\n\t\t- below\n- two\n";
    assert!(asks(moved));
    assert!(asks("- one\n\t- a\n- two\n- typed here too\n"));
}

/// The question about such a block is there until the user answers, or the
/// file has no new block any more: not only until a program writes again.
#[test]
fn page_question_about_two_new_blocks_outlives_the_next_write() {
    let (was, mine) = ("- one\n- two\n", "- one\n- typed here now\n- two\n");
    let first = "- one\n- two\n- typed here too\n";
    for (next, asks) in [
        (format!("{first}- more\n"), true),
        ("- one\n- two\n- quite another line by now\n".into(), true),
        ("- one\n- two\n".into(), false),
        ("- one more\n- two\n".into(), false),
    ] {
        let mut texts = Texts::new(Format::Md);
        let text = |text: &str| -> Option<Arc<[u8]>> { Some(Arc::from(text.as_bytes())) };
        let (was, first) = (text(was), text(first));
        let (page, left) = texts.join([&was, &text(mine), &first], &was).unwrap();
        assert_eq!(page, text(mine));
        let left = left.expect("one block or two?");
        let (page, left) = texts.join([&left, &page, &text(&next)], &left).unwrap();
        assert_eq!(left.is_some(), asks, "{next}");
        let page = String::from_utf8(page.unwrap().to_vec()).unwrap();
        assert_eq!(page.matches("typed here").count(), 1, "{page}");
    }
}

/// A block both sides added, known by its `id::`, stands there once: as it is
/// when they are the same, and with a question when they differ or stand apart.
#[test]
fn page_new_block_with_one_id_on_both_sides_is_one_block() {
    const ID: &str = "id:: 11111111-1111-4111-8111-111111111111";
    let was = "- one\n- two\n";
    let mine = format!("- one\n- pasted here\n  {ID}\n- two\n");
    for (file, asks) in [
        (mine.replace("- two", "- two more"), false),
        (mine.replace("here", "there"), true),
        (format!("{was}- pasted here\n  {ID}\n"), true),
        (mine.replace("- two", "\t- below\n- two"), true),
        (
            format!("- one\n- new\n\t- other words\n\t  {ID}\n- two\n"),
            true,
        ),
    ] {
        let joined = join_texts(Format::Md, [was, &mine, &file]);
        assert_eq!(joined.asks.is_some(), asks, "{file}");
        assert_eq!(joined.text.matches(ID).count(), 1, "{}", joined.text);
        let from = joined.asks.map_or(String::new(), |asks| asks.text);
        assert!(!from.contains(ID), "{from}");
        // By the keys the window has, the same.
        let page = |text: &str| {
            let mut page = read(text, false);
            for block in &mut page.roots {
                block.uuid = match block.raw().contains(ID) {
                    true => "pasted".into(),
                    false => block.raw().into(),
                };
            }
            page
        };
        let (a, b) = (page(was), page(&mine));
        let sides = [(was, Some(&a)), (&mine, Some(&b)), (&file, None)];
        let joined = join(Format::Md, sides.map(|(text, page)| Keyed { text, page }));
        assert_eq!(joined.asks.is_some(), asks, "{file}");
        assert_eq!(joined.text.matches(ID).count(), 1, "{}", joined.text);
    }
}

/// A block with one key on both sides that was not there before is one block:
/// its two texts are a question, and never two blocks with that key.
#[test]
fn page_new_block_with_one_key_on_both_sides_is_one_block() {
    let keyed = |text: &str, keys: [&str; 2]| {
        let mut page = read(text, false);
        for (block, key) in page.roots.iter_mut().zip(keys) {
            block.uuid = BlockId::from(uuid::Uuid::from_u128(key.len() as u128));
        }
        page
    };
    let (was, mine, file) = ("- one\n", "- typed on\n- one\n", "- typed\n- one\n");
    let pages = [mine, file].map(|text| keyed(text, ["k", "one"]));
    let mut key = || BlockId::from(uuid::Uuid::new_v4());
    let text = |text, page| Keyed { text, page };
    let [mine, file] = [text(mine, Some(&pages[0])), text(file, Some(&pages[1]))];
    let joined = join_files(
        Format::Md,
        text(was, None),
        mine,
        file,
        text(was, None),
        &[],
        &mut key,
    );
    assert_eq!(joined.text, "- typed on\n- one\n");
    assert_eq!(joined.asks.unwrap().text, "- one\n");
}

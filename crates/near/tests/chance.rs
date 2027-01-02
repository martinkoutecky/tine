//! Two windows and a core, with wishes that cross each other: all pairs on small pages, and long rows of wishes by chance.
mod small;
use acts::*;
use near::{Caret, RowState};
use rules::Place;
use small::*;
use std::collections::VecDeque;

const PAGES: [&str; 12] = [
    "",
    "- ab\n",
    "- ab\n- cd\n- ef\n",
    "- ab\n\t- cd\n- ef\n",
    "- ab\n  cd\n\n  p:: 1\n  ef\n\t- gh\n",
    "- TODO a\n\t- ```\n\t  b\n\t  ```\n",
    "- ab\n\t- cd\n\t\t- ef\n",
    "-\n- a\n  collapsed:: true\n\t- b\n",
    "- a\n- id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\t- b\n",
    // letters of two, three and four bytes at both ends of the words
    "- éaž\n- €b\u{a0}c€\n- 😀d😀\n",
    "- 😀 ž\n  éa\n\n  €:: č\n  ž€\n\t- [[ďábel]] #ž\n",
    "- TODO č\n\t- * é\n\t  \u{a0}* 😀\n\t- ž\n",
];

/// Something the hand can do, by the number of the row and what is done there.
#[derive(Clone, Copy, Debug)]
struct Deed {
    row: usize,
    kind: usize,
}
const KINDS: usize = 24;

/// Does it, if it can be done on what the screen shows.
fn does(screen: &mut Screen, deed: Deed, [letter, second]: [&str; 2]) -> bool {
    let rows = &screen.rows[&1];
    let Some(row) = rows.get(deed.row).cloned() else { return false };
    let end = row.text.encode_utf16().count();
    let first = row.text.chars().next().map_or(0, char::len_utf16);
    let last = row.text.chars().next_back().map_or(0, char::len_utf16);
    let at = Caret { section: 1, block: row.block, at: if deed.kind.is_multiple_of(2) { 0 } else { end } };
    let (page, blocks) = (PAGE, vec![row.block]);
    let is_block = row.state == RowState::Block;
    let other = |n: usize| rows.get((deed.row + n) % rows.len()).filter(|r| r.block != row.block).map(|r| r.block);
    let upper = deed.row.checked_sub(1).map(|i| rows[i].block);
    match deed.kind {
        0 | 1 => {
            screen.goes(Some(at));
            if screen.caret.is_none() {
                return false;
            }
            screen.writes(letter);
            screen.writes(second);
        }
        2 | 3 => {
            screen.goes(Some(at));
            screen.enters();
        }
        4 if end > 0 => {
            screen.goes(Some(at));
            screen.types(at, first, "");
        }
        5 if end > first => {
            screen.goes(Some(Caret { at: first, ..at }));
            screen.enters();
        }
        6 if is_block => screen.wishes(What::Indent(Indent { page, blocks })),
        7 if is_block => screen.wishes(What::Outdent(Outdent { page, blocks })),
        8 if is_block => screen.wishes(What::Shift(Shift { page, blocks, down: true, day: None })),
        9 if is_block => screen.wishes(What::Shift(Shift { page, blocks, down: false, day: None })),
        10 if is_block => {
            screen.goes(Some(at));
            screen.wishes(What::Join(Join { page, upper, lower: row.block }));
        }
        11 if is_block => {
            let blocks = screen.near.seen(1, &blocks);
            screen.wishes(What::Delete(Delete { page, blocks, unseen: false }));
        }
        12 | 13 if is_block => {
            let Some(target) = other(deed.kind - 11) else { return false };
            let to = Place { page, under: Some(target).filter(|_| deed.kind == 12), after: None };
            screen.wishes(What::Move(Move { page, blocks, to }));
        }
        14 if is_block => screen.wishes(What::Tick(Tick { page, block: row.block })),
        15 if is_block => screen.wishes(What::Fold(Fold::one(page, row.block, !row.folded))),
        16 if is_block => {
            screen.goes(Some(at));
            screen.wishes(What::SplitLines(SplitLines { page, block: row.block }));
        }
        17 | 18 if is_block => {
            let copied = screen.near.copied(1, &blocks).unwrap();
            if deed.kind == 17 {
                let blocks = screen.near.seen(1, &blocks);
                screen.wishes(What::Cut(Cut { page, blocks, unseen: false }));
            }
            let rows = &screen.rows[&1];
            let Some(row) = rows.get(deed.row % rows.len().max(1)).cloned() else { return false };
            let at = Caret { section: 1, block: row.block, at: row.text.encode_utf16().count() };
            screen.goes(Some(at));
            screen.pastes(at, at.at, &copied.text, Some(copied.clip));
            screen.writes(letter);
            screen.writes(second);
        }
        19 => {
            screen.goes(Some(at));
            screen.pastes(at, end, "- p\n\t- q\n\t  r", None);
        }
        // a part of the row is chosen: with its first letter, with its last one, or all
        20..=22 if is_block && end > 0 => {
            let (from, to) = [(0, first), (end - last, end), (0, end)][deed.kind - 20];
            screen.goes(Some(at));
            let Some(part) = screen.near.part(Caret { at: from, ..at }, to) else { return false };
            let stands = |s: &Screen| s.near.stands(1, &part.letters).map(|(at, to)| (at.at, to));
            // before the core has answered, letters of one row may still be named by two blocks (C4), and some are left out
            let is_known = screen.near.unanswered().is_empty();
            assert!(stands(screen) == Some((from, to)) || !is_known, "{row:?}");
            let format = Format { at: part.at, letters: Some(part.letters.clone()), how: page::Formatting::Bold };
            screen.wishes(What::Format(format));
            stands(screen); // it may be drawn otherwise now, but it is answered
        }
        23 => {
            screen.goes(Some(at));
            if screen.caret.is_none() {
                return false;
            }
            screen.near.hold(1, at.block);
            screen.writes(letter);
            screen.writes(second);
            let done = screen.near.reads(at, &format!("{}{letter}{second}", row.text), None, 0, now());
            screen.done(done);
            let released = screen.near.release();
            screen.draw(released);
        }
        _ => return false,
    }
    true
}

struct World {
    core: Core,
    screens: [Screen; 2],
    /// What the core has said and a window has not heard.
    under_way: [VecDeque<News>; 2],
    source: &'static str,
    typed: [[&'static str; 2]; 2],
    deeds: Vec<(usize, Deed)>,
}

impl World {
    fn of(source: &'static str) -> Self {
        Self::with_samples(source, 0)
    }
    fn with_samples(source: &'static str, offset: usize) -> Self {
        // Count each writer's characters even when a selection splits a sample.
        let mut used = source.to_owned();
        let mut samples = (offset..offset + sim_signs::SAMPLES.len()).map(sim_signs::sample);
        let typed = std::array::from_fn(|_| {
            std::array::from_fn(|_| {
                let sample = samples.find(|s| s.chars().all(|c| !c.is_ascii() && !used.contains(c))).unwrap();
                used.push_str(sample);
                sample
            })
        });
        let core = Core::of(&[source]);
        let screens = [Screen::of(&core, ME, &[PAGE]), Screen::of(&core, YOU, &[PAGE])];
        World { core, screens, typed, under_way: Default::default(), source, deeds: vec![] }
    }
    fn does(&mut self, who: usize, deed: Deed) -> bool {
        let done = does(&mut self.screens[who], deed, self.typed[who]);
        if done {
            self.deeds.push((who, deed));
        }
        done
    }
    /// The next wish of this window comes to the core.
    fn sends(&mut self, who: usize) -> bool {
        if self.screens[who].out.is_empty() {
            return false;
        }
        let wish = self.screens[who].out.remove(0);
        let news = self.core.take(self.screens[who].me, &wish);
        self.under_way.iter_mut().for_each(|u| u.push_back(news.clone()));
        true
    }
    fn hears(&mut self, who: usize) -> bool {
        let Some(news) = self.under_way[who].pop_front() else { return false };
        self.screens[who].hear(news);
        true
    }
    fn settles(&mut self) {
        self.screens.iter_mut().for_each(|s| s.goes(None));
        while (0..2).any(|who| self.sends(who) || self.hears(who)) {}
        let fresh = Screen::of(&self.core, Sender { log: 1, count: 3 }, &[PAGE]).shows();
        for screen in &self.screens {
            assert!(screen.near.unanswered().is_empty());
            assert_eq!(screen.shows(), fresh, "on {:?}: {:?}", self.source, self.deeds);
        }
        self.legal();
    }
    fn legal(&self) {
        let mut depth = 0;
        for block in self.core.pages.get(PAGE).unwrap().blocks() {
            assert!(block.depth <= depth, "too deep, on {:?}: {:?}", self.source, self.deeds);
            depth = block.depth + 1;
        }
    }
    /// The letters of nobody are gone, unless somebody had seen them when he took them away.
    fn letters_stand(&self) {
        let text = self.core.visible(PAGE);
        for (who, letters) in self.typed.iter().enumerate() {
            let typed = self.deeds.iter().filter(|d| d.0 == who && [0, 1, 17, 18, 23].contains(&d.1.kind)).count();
            let stands = |c: char| text.matches(c).count();
            let letters = letters.concat();
            for letter in letters.chars() {
                assert_eq!(
                    stands(letter),
                    typed * letters.matches(letter).count(),
                    "{letter} in {text:?} on {:?}: {:?}",
                    self.source,
                    self.deeds
                );
            }
        }
    }
}

/// Neither has heard of the other when he acts.
#[test]
fn all_pairs() {
    let mut count = 0;
    for source in PAGES {
        for (a, b) in (0..4 * KINDS).flat_map(|a| (0..4 * KINDS).map(move |b| (a, b))) {
            let deed = |n: usize| Deed { row: n / KINDS, kind: n % KINDS };
            for first in 0..2 {
                let mut world = World::of(source);
                if !world.does(0, deed(a)) || !world.does(1, deed(b)) {
                    break;
                }
                while world.sends(first) {}
                world.settles();
                // whoever erased or deleted had not seen the other's letters
                if ![a, b].iter().any(|n| n % KINDS == 4) {
                    world.letters_stand();
                }
                count += 1;
            }
        }
    }
    assert!(count > 10_000, "only {count}");
}

/// Like any good pupil it always does the same.
struct Dice(u64);
impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }
}

/// So many, counted from `FROM`: who runs for long sets it, and new cases come each time.
fn seeds(many: u64) -> std::ops::Range<u64> {
    let from = std::env::var("FROM").map_or(0, |n| n.parse().unwrap());
    from..from + many
}

#[test]
fn long_rows_by_chance() {
    for run in seeds(std::env::var("RUNS").map_or(400, |n| n.parse().unwrap())) {
        let mut dice = Dice(0x9E37_79B9 * (run + 1));
        let mut world = World::with_samples(PAGES[dice.throw(PAGES.len())], run as usize);
        for _ in 0..60 {
            let who = dice.throw(2);
            match dice.throw(5) {
                0 | 1 => {
                    let row = dice.throw(world.screens[who].rows[&1].len().max(1));
                    world.does(who, Deed { row, kind: dice.throw(KINDS) });
                }
                2 | 3 => {
                    world.sends(who);
                }
                _ => {
                    world.hears(who);
                }
            }
        }
        world.settles();
    }
}

/// One has chosen a part of a row and waits, or his cursor goes elsewhere; meanwhile the other writes into it, splits, joins and moves
/// rows. What the first writes then comes once, and nothing of the other's goes.
#[test]
fn what_waits_by_chance() {
    let mut count = 0;
    for run in seeds(3_000) {
        let mut dice = Dice(0x9E37_79B9 * (run + 1));
        let mut world = World::with_samples(PAGES[dice.throw(PAGES.len())], run as usize);
        let rows = &world.screens[0].rows[&1];
        let Some(row) = rows.get(dice.throw(rows.len().max(1))).cloned() else { continue };
        let ends: Vec<usize> = row
            .text
            .char_indices()
            .map(|(i, _)| i)
            .chain([row.text.len()])
            .map(|i| row.text[..i].encode_utf16().count())
            .collect();
        let (at, anchor) = (ends[dice.throw(ends.len())], ends[dice.throw(ends.len())]);
        let at = Caret { section: 1, block: row.block, at };
        let done = world.screens[0].near.select(at, anchor, now());
        world.screens[0].done(done);
        let Some(place) = world.screens[0].near.stamped(at, Some(anchor)) else { continue };
        let goes_away = dice.throw(2) == 0;
        if goes_away {
            world.screens[0].goes(None);
        }
        for _ in 0..12 {
            match dice.throw(4) {
                0 => {
                    let row = dice.throw(world.screens[1].rows[&1].len().max(1));
                    let kind = [0, 1, 0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 12, 13, 23][dice.throw(15)];
                    world.does(1, Deed { row, kind });
                }
                1 => _ = world.sends(1),
                _ => _ = world.hears(0),
            }
        }
        if goes_away {
            let Some(done) = world.screens[0].near.go_to(None, &place, false, now()) else { continue };
            world.screens[0].done(done);
        }
        let Some(caret) = world.screens[0].caret else { continue };
        let anchor = world.screens[0].last.anchor.unwrap_or(caret.at);
        world.screens[0].types(Caret { at: caret.at.min(anchor), ..caret }, caret.at.max(anchor), "@");
        world.settles();
        world.letters_stand();
        // a first block of nothing but properties becomes the head
        assert_eq!(
            world.core.whole(PAGE).matches('@').count(),
            1,
            "seed {run}, on {:?}: {:?}",
            world.source,
            world.deeds
        );
        count += 1;
    }
    assert!(count > 1_500, "only {count}");
}

//! Deliberately careless ways to take a file in. They are here to show that the tests can fail: which rule and which case
//! catches which of them is printed and checked by `careless_ones_are_caught`.
use crate::desk::{PAGE, Row, TakeIn, Typing, Want, align, arrange, standing};
use acts::Told;
use foreign::{Seen, Taken};
use rules::{Block, BlockId, Edit, Page, Pages, Stamps, apply};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

pub const ALL: &[(&str, TakeIn)] = &[
    ("the file wins", file_wins),
    ("mine wins", mine_wins),
    ("mine wins, the file forgotten", file_forgotten),
    ("both, one below the other", one_below_the_other),
    ("by lines, he had read the last version", |s, st| by_lines(s, st, Way::LAST)),
    ("by lines, he had read the oldest version", |s, st| by_lines(s, st, Way { oldest: true, ..Way::LAST })),
    ("by lines, a line changed by both by letters", |s, st| by_lines(s, st, Way { mixes: true, ..Way::LAST })),
    ("by lines, all blocks made anew", |s, st| by_lines(s, st, Way { renews: true, ..Way::LAST })),
    ("by lines, equal lines are one block", |s, st| by_lines(s, st, Way { twins: true, ..Way::LAST })),
    ("by lines, nothing is told", |s, st| by_lines(s, st, Way { silent: true, ..Way::LAST })),
    ("the file wins, and what both removed is back", both_removed_is_back),
    ("the file wins, or mine, by turns", by_turns),
    ("mine is put behind his in every line", both_in_a_line),
];

fn taken(edit: Edit, base: Row) -> Taken {
    Taken { edit, base, kept: vec![], old: vec![], told: vec![] }
}
fn alone(page: &Page) -> Pages {
    let mut pages = Pages::default();
    pages.put(Arc::new(page.clone()));
    pages
}
fn new_blocks(row: &[Arc<Block>]) -> Vec<Want> {
    row.iter().map(|b| Want { from: None, depth: b.depth, text: b.text().to_owned() }).collect()
}
/// The page as it is after the edit.
fn row_after(page: &Page, edit: &Edit) -> Row {
    standing(apply(&alone(page), edit).get(PAGE).expect("just put"))
}

fn file_wins(seen: &Seen, stamps: &mut Stamps) -> Taken {
    let edit = arrange(&alone(seen.page), Some(seen.new[0].text()), &new_blocks(&seen.new[1..]), Typing::Words, stamps);
    let base = row_after(seen.page, &edit);
    taken(edit, base)
}

fn by_turns(seen: &Seen, stamps: &mut Stamps) -> Taken {
    // for each thread, so that nothing depends on what else runs
    thread_local!(static ASKED: Cell<u64> = const { Cell::new(0) });
    if ASKED.replace(ASKED.get() + 1).is_multiple_of(2) { file_wins(seen, stamps) } else { mine_wins(seen, stamps) }
}

fn both_in_a_line(seen: &Seen, stamps: &mut Stamps) -> Taken {
    let texts = |row: &[Arc<Block>]| -> Vec<String> { row.iter().map(|b| b.text().to_owned()).collect() };
    if seen.versions.iter().any(|v| texts(&v.row) == texts(seen.new)) {
        return mine_wins(seen, stamps);
    }
    let mine = standing(seen.page);
    let mut want = new_blocks(&seen.new[1..]);
    for (line, mine) in want.iter_mut().zip(&mine[1..]).filter(|(line, mine)| line.text != mine.text()) {
        line.text = format!("{} {}", line.text, mine.text()).trim().to_owned();
    }
    let edit = arrange(&alone(seen.page), Some(seen.new[0].text()), &want, Typing::Words, stamps);
    taken(edit, seen.new.to_vec())
}

fn both_removed_is_back(seen: &Seen, stamps: &mut Stamps) -> Taken {
    let texts = |row: &[Arc<Block>]| -> Vec<String> { row.iter().skip(1).map(|b| b.text().to_owned()).collect() };
    let old = seen.versions.first().map(|v| v.row.clone()).unwrap_or_default();
    let (his, mine) = (texts(seen.new), texts(&standing(seen.page)));
    if texts(&old) == his {
        return mine_wins(seen, stamps);
    }
    let mut want = new_blocks(&seen.new[1..]);
    let is_gone = |b: &&Arc<Block>| !his.iter().chain(&mine).any(|t| t == b.text());
    want.extend(new_blocks(&old.iter().skip(1).filter(is_gone).cloned().collect::<Vec<_>>()));
    let edit = arrange(&alone(seen.page), Some(seen.new[0].text()), &want, Typing::Words, stamps);
    taken(edit, seen.new.to_vec())
}

fn mine_wins(seen: &Seen, _: &mut Stamps) -> Taken {
    taken(Edit::default(), seen.new.to_vec())
}

fn file_forgotten(seen: &Seen, _: &mut Stamps) -> Taken {
    let last = seen.versions.last().map_or_else(|| standing(seen.page), |v| v.row.clone());
    taken(Edit::default(), last)
}

fn one_below_the_other(seen: &Seen, stamps: &mut Stamps) -> Taken {
    let keep = |b: &Arc<Block>| Want { from: Some(b.id), depth: b.depth, text: b.text().to_owned() };
    let mut want: Vec<Want> = standing(seen.page)[1..].iter().map(keep).collect();
    want.extend(new_blocks(&seen.new[1..]));
    taken(arrange(&alone(seen.page), None, &want, Typing::Words, stamps), seen.new.to_vec())
}

#[derive(Clone, Copy)]
struct Way {
    oldest: bool,
    mixes: bool,
    renews: bool,
    twins: bool,
    silent: bool,
}
impl Way {
    const LAST: Way = Way { oldest: false, mixes: false, renews: false, twins: false, silent: false };
}

/// As Git does it, block by block: against one version, and a block that both changed stands there twice.
fn by_lines(seen: &Seen, stamps: &mut Stamps, way: Way) -> Taken {
    let version = if way.oldest { seen.versions.first() } else { seen.versions.last() };
    let head = [Arc::new(Block::new(seen.page.head().id, 0, String::new(), seen.page.head().id.0))];
    let old = version.map_or(&head[..], |v| if v.row.is_empty() { &head[..] } else { &v.row });
    let mine: Row = standing(seen.page);
    let old_text: HashMap<BlockId, &Arc<Block>> = old[1..].iter().map(|b| (b.id, b)).collect();
    let my_text: HashMap<BlockId, &Arc<Block>> = mine[1..].iter().map(|b| (b.id, b)).collect();
    let pairs = align(&old[1..], &seen.new[1..]);

    let mut want: Vec<Want> = Vec::new();
    let mut others: Vec<(Option<BlockId>, u16, String)> = Vec::new();
    for (new, pair) in seen.new[1..].iter().zip(&pairs) {
        let fresh = |t: &str| Want { from: None, depth: new.depth, text: t.to_owned() };
        let Some(was) = pair.map(|i| &old[1 + i]) else {
            want.push(fresh(new.text()));
            continue;
        };
        let is_same = new.text() == was.text();
        match my_text.get(&was.id) {
            None if is_same => {}
            None => want.push(fresh(new.text())),
            Some(my) => {
                let depth = if my.depth == was.depth { new.depth } else { my.depth };
                let mut text = if my.text() == was.text() { new.text() } else { my.text() }.to_owned();
                if !is_same && my.text() != was.text() && my.text() != new.text() {
                    if way.mixes {
                        text = mixed(was.text(), my.text(), new.text());
                    } else {
                        let lines = new.text().lines().filter(|l| !l.starts_with("id::"));
                        others.push((Some(was.id), depth, lines.collect::<Vec<_>>().join("\n")));
                    }
                }
                want.push(Want { from: Some(was.id), depth, text });
            }
        }
    }
    let mut stayed = Vec::new();
    for (i, my) in mine.iter().enumerate().skip(1) {
        if want.iter().any(|w| w.from == Some(my.id)) {
            continue;
        }
        if let Some(was) = old_text.get(&my.id) {
            if was.text() == my.text() {
                continue;
            }
            stayed.push(my.id);
        }
        let above = mine[1..i].iter().rev().find_map(|a| want.iter().position(|w| w.from == Some(a.id)));
        let at = above.map_or(0, |a| a + 1);
        want.insert(at, Want { from: Some(my.id), depth: my.depth, text: my.text().to_owned() });
    }
    let (old_head, my_head, new_head) = (old[0].text(), mine[0].text(), seen.new[0].text());
    let head = if my_head == old_head { new_head } else { my_head };
    if my_head != old_head && new_head != old_head && my_head != new_head {
        others.push((None, 0, new_head.to_owned()));
    }
    let mut places = Vec::new();
    for (mine, depth, text) in others {
        let mut at = want.len();
        if let Some(first) = want.iter().position(|w| mine.is_some() && w.from == mine) {
            at = (first + 1..want.len()).find(|&i| want[i].depth <= depth).unwrap_or(want.len());
        }
        places.iter_mut().filter(|p: &&mut (_, usize)| p.1 >= at).for_each(|p| p.1 += 1);
        want.insert(at, Want { from: None, depth, text });
        places.push((mine, at));
    }

    if way.renews {
        want.iter_mut().for_each(|w| w.from = None);
    }
    let edit = arrange(&alone(seen.page), Some(head), &want, Typing::Words, stamps);
    let after = row_after(seen.page, &edit);
    let mut told: Vec<Told> = places
        .iter()
        .map(|(mine, at)| Told::TwoWordings { page: seen.page.id, mine: *mine, other: after[1 + at].id })
        .collect();
    if !stayed.is_empty() {
        told.push(Told::Stayed { page: seen.page.id, blocks: stayed });
    }
    if way.silent || way.renews {
        told.clear();
    }

    // the file's rows, each as the block that stands on the page with this text
    let mut free: Vec<&Arc<Block>> = after[1..].iter().collect();
    let mut base = vec![seen.new[0].clone()];
    for new in &seen.new[1..] {
        match free.iter().position(|b| b.text() == new.text()) {
            Some(i) => {
                let there = if way.twins { free[i] } else { free.remove(i) };
                base.push(at_depth(there, new.depth));
            }
            None => base.push(new.clone()),
        }
    }
    Taken { edit, base, kept: vec![], old: vec![], told }
}

fn at_depth(block: &Arc<Block>, depth: u16) -> Arc<Block> {
    let mut block = Block::clone(block);
    block.depth = depth;
    Arc::new(block)
}

/// What differs between `was` and `new`, put into `my` at the same distance from the start.
fn mixed(was: &str, my: &str, new: &str) -> String {
    let (was, my, new): (Vec<char>, Vec<char>, Vec<char>) =
        (was.chars().collect(), my.chars().collect(), new.chars().collect());
    let front = was.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let back = was[front..].iter().rev().zip(new[front..].iter().rev()).take_while(|(a, b)| a == b).count();
    let from = front.min(my.len());
    let to = my.len().saturating_sub(back).max(from);
    my[..from].iter().chain(&new[front..new.len() - back]).chain(&my[to..]).collect()
}

/// For `adopt`: what it must not be.
pub const ADOPTERS: &[(&str, crate::Adopt)] = &[
    ("all anew", |_, row| row.to_vec()),
    ("by place", |before, row| {
        let mut out: Row = row.to_vec();
        for (new, old) in out.iter_mut().zip(before) {
            if new.text().len() == old.text().len() {
                *new = Arc::new(Block::of(old.id, new.depth, new.text().to_owned(), old.letters(0..old.text().len())));
            } else {
                Arc::make_mut(new).id = old.id;
            }
        }
        out
    }),
    ("the old row", |before, _| before.to_vec()),
    ("the same letters twice", |before, row| {
        let one = |b: &Arc<Block>| {
            let old = before.iter().find(|o| o.text() == b.text());
            old.map_or(b.clone(), |o| at_depth(o, b.depth))
        };
        row.iter().map(one).collect()
    }),
];

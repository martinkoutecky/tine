//! Many changes of one block are made with one way through it: that must be the same as one after the other, to the last stretch.
mod small;
use rules::Change::{self, Erase, Hide, Put, Show, Take, Type, Wake};
use rules::{BlockId, Fresh, Letters, Pages, Place, Run, Spot, Stamp};
use small::*;

struct Chance(u64);

impl Chance {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as usize % end
    }
    fn of<T: Copy>(&mut self, these: &[T]) -> T {
        these[self.below(these.len())]
    }
}

fn mine(n: u32) -> Stamp {
    Stamp::new(7, n)
}

/// All in one edit, and the same with each letter run and each text in an edit of its own.
fn some(block: BlockId, other: BlockId, pages: &Pages, next: &mut u32, chance: &mut Chance) -> [Vec<Change>; 2] {
    let held = pages.get(PAGE).unwrap().blocks().find(|b| b.id == block).unwrap();
    // letters that stand, are erased or hidden, or have gone to the other block, and one that nobody knows
    let all = held.stretches().iter().flat_map(|s| (0..s.run.len).map(|n| s.run.first.plus(n)));
    let known: Vec<Stamp> = all.chain([mine(99_999)]).collect();
    let many = 1 + chance.below(12);
    let runs: Vec<Run> = (0..many).map(|_| Run::new(chance.of(&known), 1 + chance.below(5) as u32)).collect();
    let letters = |runs: &[Run]| Letters { page: PAGE, block, runs: runs.to_vec() };
    let wake = |runs: &[Run]| Wake { page: PAGE, blocks: vec![], letters: vec![letters(runs)] };
    let erase = |runs: &[Run]| Erase { letters: letters(runs) };
    let hide = |runs: &[Run]| Hide { letters: letters(runs) };
    let show = |runs: &[Run]| Show { letters: letters(runs) };
    match chance.below(9) {
        0 => [vec![erase(&runs)], runs.iter().map(|r| erase(&[*r])).collect()],
        1 => [vec![wake(&runs)], runs.iter().map(|r| wake(&[*r])).collect()],
        2 => {
            let to = Spot { page: PAGE, block: other, behind: None };
            let take = vec![Take { letters: letters(&runs[..1]), to }];
            [take.clone(), take]
        }
        3 => [vec![hide(&runs)], runs.iter().map(|r| hide(&[*r])).collect()],
        4 => [vec![show(&runs)], runs.iter().map(|r| show(&[*r])).collect()],
        _ => {
            let mut text = || {
                let (text, behind) = (chance.of(&["x", "žy", "    ", "\n", "k\nž\n"]), chance.of(&known));
                let behind = (chance.below(6) > 0).then_some(behind);
                let first = mine(*next);
                *next += text.len() as u32;
                Type { spot: Spot { page: PAGE, block, behind }, first, text: text.into() }
            };
            let texts: Vec<Change> = (0..many).map(|_| text()).collect();
            [texts.clone(), texts]
        }
    }
}

#[test]
fn many_changes_of_one_block_are_as_one_after_the_other() {
    let mut chance = Chance(1);
    for round in 0..5000 {
        let mut next = 10;
        let mut p = pages("ažb€cd😀ef\nlower");
        let mut block = id(&p, "ažb€cd😀ef");
        if round % 5 == 0 {
            block = BlockId(mine(0));
            let place = Place { page: PAGE, under: None, after: None };
            p = done(&p, [Put { place, blocks: vec![Fresh::empty(block)] }]);
        }
        let other = id(&p, "lower");
        for _ in 0..6 {
            let [at_once, singly] = some(block, other, &p, &mut next, &mut chance);
            let one_by_one = singly.iter().fold(p.clone(), |p, change| done(&p, [change.clone()]));
            p = done(&p, at_once.clone());
            assert_eq!(p.get(PAGE).unwrap().row(), one_by_one.get(PAGE).unwrap().row(), "round {round}: {at_once:?}");
        }
    }
}

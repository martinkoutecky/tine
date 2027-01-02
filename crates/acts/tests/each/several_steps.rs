//! Undo and Redo over several steps (T8).
use super::back::said;
use super::law::Chance;
use super::small::{Graph, PAGE};
use acts::{Back, Delete, Indent, Move, Outcome, Outdent, Shift, What};
use rules::{BlockId, Place, apply};

/// Deleted, moved and indented by chance, several times: each Undo brings back what stood before its step, in its order, also
/// where what was deleted earlier comes back beside what was moved later; and each Redo what stood after it.
#[test]
fn several_steps_go_back_one_after_the_other() {
    let rounds: u64 = std::env::var("ROUNDS").map_or(3000, |n| n.parse().unwrap());
    let mut done_in_all = 0;
    for round in 1..=rounds {
        let mut chance = Chance(0x1234_5678_9abc_def1 ^ round.wrapping_mul(0x9e37_79b9));
        let (mut source, mut depth) = (String::new(), 0);
        for name in ["a", "b", "c", "d", "e", "f"] {
            depth = if name == "a" { 0 } else { *chance.of(&(0..=depth + 1).collect::<Vec<usize>>()) };
            source += &format!("{}- {name}\n", "\t".repeat(depth));
        }
        let mut g = Graph::of(&source);
        let (mut steps, mut stood, mut names) = (vec![], vec![g.pages.clone()], vec![]);
        for _ in 0..*chance.of(&[2, 3, 4, 5]) {
            let blocks: Vec<BlockId> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
            if blocks.is_empty() {
                break;
            }
            let (block, other) = (*chance.of(&blocks), *chance.of(&blocks));
            let what = match chance.of(&[0, 0, 1, 2, 3, 4, 5]) {
                0 => {
                    let text = g.pages.get(PAGE).unwrap().block(block).unwrap().text().to_owned();
                    What::Delete(Delete { page: PAGE, blocks: g.seen(&[&text]), unseen: false })
                }
                1 => What::Shift(Shift { page: PAGE, blocks: vec![block], down: true, day: None }),
                2 => What::Shift(Shift { page: PAGE, blocks: vec![block], down: false, day: None }),
                3 => What::Indent(Indent { page: PAGE, blocks: vec![block] }),
                4 => What::Outdent(Outdent { page: PAGE, blocks: vec![block] }),
                _ => {
                    let to = Place { page: PAGE, under: None, after: Some(other) };
                    What::Move(Move { page: PAGE, blocks: vec![block], to })
                }
            };
            names.push(format!("{what:?}"));
            let wish = g.wish(what);
            let Outcome::Edited(done) = g.outcome(&wish) else { continue };
            steps.push(Back::of(&g.pages, &done.edit));
            g.pages = apply(&g.pages, &done.edit);
            stood.push(g.pages.clone());
        }
        done_in_all += steps.len();
        let mut again = vec![];
        for (i, step) in steps.iter().enumerate().rev() {
            let edit = step.reverse(&g.pages);
            again.push(Back::of(&g.pages, &edit));
            g.pages = apply(&g.pages, &edit);
            assert_eq!(said(&g.pages), said(&stood[i]), "round {round}, Undo of step {i} of {names:#?} on\n{source}");
        }
        for (i, step) in again.iter().rev().enumerate() {
            g.pages = apply(&g.pages, &step.reverse(&g.pages));
            assert_eq!(
                said(&g.pages),
                said(&stood[i + 1]),
                "round {round}, Redo of step {i} of {names:#?} on\n{source}"
            );
        }
    }
    assert!(done_in_all as u64 > 2 * rounds, "{done_in_all}");
}

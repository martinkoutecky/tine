//! What another program had taken away and now stands in a text again comes back as the block and the letters it was (R1).
use crate::Seen;
use crate::adopt::adopted;
use crate::join::Joined;
use crate::line::{Letter, Line};
use rules::{Block, BlockId, Stamp, Standing};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// `version`: the one he had read, as it was then.
pub(crate) fn give_back_names(joined: &mut Joined, seen: &Seen, version: &[Arc<Block>]) {
    // what the page remembers and doesn't show
    let (mut blocks, mut homes) = (HashSet::new(), HashMap::new());
    for block in seen.page.row().iter().filter(|b| !matches!(b.standing, Standing::Moved(_))) {
        blocks.extend((!block.is_here()).then_some(block.id));
        let letters = Line::all(block).letters.into_iter().filter(|l| !l.stands || !block.is_here());
        homes.extend(letters.map(|l| (l.stamp, block.id)));
    }
    for line in joined.goals.iter().filter(|g| g.is_here).map(|g| &g.line).chain(&joined.base) {
        blocks.remove(&line.id);
        for letter in line.letters.iter().filter(|l| l.stands) {
            homes.remove(&letter.stamp);
        }
    }
    let mut of_block: HashMap<BlockId, BlockId> = HashMap::new();
    let mut of_letter: HashMap<Stamp, Stamp> = HashMap::new();
    for ((base, new), old) in joined.base.iter().zip(seen.new).zip(adopted(version, seen.new).row) {
        let new_letters = Line::seen(new).letters;
        let letters = base.letters.iter().zip(&new_letters).zip(&old.letters);
        let back = letters.filter(|((base, new), old)| base.stamp == new.stamp && homes.contains_key(&old.stamp));
        let back: Vec<(Stamp, &Letter)> = back.map(|((base, _), old)| (base.stamp, old)).collect();
        if base.id == new.id && back.iter().any(|(_, old)| !old.is_blank()) && blocks.remove(&old.id) {
            of_block.insert(base.id, old.id);
        }
        of_letter.extend(back.into_iter().map(|(new, old)| (new, old.stamp)));
    }
    if of_block.is_empty() && of_letter.is_empty() {
        return;
    }
    let block = |id: BlockId| of_block.get(&id).copied().unwrap_or(id);
    // it doesn't leave the block that remembers it
    let mut stay: HashMap<Stamp, Stamp> = HashMap::new();
    for goal in joined.goals.iter().filter(|g| g.is_here) {
        let at = block(goal.line.id);
        let known = goal.line.letters.iter().filter_map(|l| of_letter.get_key_value(&l.stamp));
        stay.extend(known.filter(|(_, old)| homes[*old] == at));
    }
    let back: HashSet<Stamp> = stay.values().copied().collect();
    let woken: HashSet<BlockId> = of_block.values().copied().collect();
    joined.goals.retain(|g| g.is_here || !woken.contains(&g.line.id));
    for line in joined.goals.iter_mut().map(|g| &mut g.line) {
        line.letters.retain(|l| l.stands || !back.contains(&l.stamp));
    }
    for line in joined.goals.iter_mut().map(|g| &mut g.line).chain(&mut joined.base) {
        line.id = block(line.id);
        let letters = line.letters.iter_mut();
        letters.for_each(|l| l.stamp = stay.get(&l.stamp).copied().unwrap_or(l.stamp));
    }
    for (his, ours) in &mut joined.two_wordings {
        (*his, *ours) = (block(*his), block(*ours));
    }
    joined.stayed.iter_mut().for_each(|b| *b = block(*b));
}

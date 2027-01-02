//! Two wordings of one block (D6).
use super::{Goal, Joined};
use crate::line::{Letter, Line};
use acts::Told;
use page::{PropertyName, set_property};
use rules::{BlockId, Page, Stamp, Stamps};
use std::collections::{HashMap, HashSet};

impl Joined {
    /// D6: ours first, the other behind our block and all under it, without `id::`. Of the head's it is the last block. In
    /// `base` his line is that new block. Of what he has joined to it, what stands in another block here stays there.
    pub(crate) fn put_other_wordings(&mut self, page: &Page, stamps: &mut Stamps) -> Vec<Told> {
        let (kind, mut told) = (page.kind(), Vec::new());
        for (line, ours) in std::mem::take(&mut self.two_wordings).into_iter().rev() {
            let at = self.goals.iter().position(|g| g.line.id == ours).expect("ours stands on the page");
            let depth = self.goals[at].line.depth;
            let ends = |g: &Goal| g.is_here && g.line.depth <= depth;
            let end = if at == 0 { None } else { self.goals[at + 1..].iter().position(ends) };
            let end = end.map_or(self.goals.len(), |n| at + 1 + n);
            let known: HashSet<BlockId> = self.base.iter().map(|l| l.id).collect();
            let others = self.goals.iter().filter(|g| g.is_here && g.line.id != ours).flat_map(|g| &g.line.letters);
            let elsewhere: HashSet<Stamp> = others.filter(|l| l.stands).map(|l| l.stamp).collect();
            let on_page: HashSet<Stamp> = self.goals.iter().flat_map(|g| &g.line.letters).map(|l| l.stamp).collect();
            let his = self.base.iter_mut().find(|l| l.id == line).expect("it is there");
            for letter in &mut his.letters {
                if on_page.contains(&letter.stamp) && !elsewhere.contains(&letter.stamp) {
                    letter.stamp = stamps.take(1).first;
                }
            }
            let mut other = Line { depth, ..his.clone() };
            other.letters.retain(|l| !elsewhere.contains(&l.stamp));
            for patch in set_property(&other.block(), kind, &PropertyName::ID, None).into_iter().rev() {
                other.letters.drain(patch.part);
            }
            while other.letters.last().is_some_and(Letter::is_blank) {
                other.letters.pop();
            }
            // it may stand there already, since he wrote the same before
            let mut beside = self.goals[end..].iter().take_while(|g| g.is_here && !known.contains(&g.line.id));
            if let Some(there) = beside.find(|g| g.line.text() == other.text()) {
                his.id = there.line.id;
                let there = there.line.letters.iter().filter(|l| l.stands).map(|l| l.stamp);
                let stamps: HashMap<Stamp, Stamp> = other.letters.iter().map(|l| l.stamp).zip(there).collect();
                his.letters.iter_mut().for_each(|l| l.stamp = *stamps.get(&l.stamp).unwrap_or(&l.stamp));
                continue;
            }
            his.id = stamps.block();
            other.id = his.id;
            told.push(Told::TwoWordings { page: page.id, mine: (at > 0).then_some(ours), other: other.id });
            self.goals.insert(end, Goal { line: other, is_here: true });
        }
        told
    }
}

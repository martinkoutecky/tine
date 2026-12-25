//! An operation's durable record, and what a start does with one a crash cut
//! off, in the Quint oracle.
use super::*;

/// Quint: Cut, one fault at the start's `at`-th write.
#[derive(Clone, Debug)]
pub(super) struct Cut {
    pub at: i64,
    pub kind: String,
    pub p: usize,
    pub v: Text,
}

/// Quint: Run, with the state it works on.
struct Run<'a> {
    x: &'a State,
    s: Sys,
    g: Ghost,
    n: i64,
    dead: bool,
    /// The pages whose file was written after their draft was (s3.6).
    later: &'a [usize],
    cut: Option<&'a Cut>,
    settled: BTreeSet<usize>,
}

const NOCARRY: (i64, i64) = (NONE, NONE);

/// Quint: carried, before anything was published for a move.
pub(super) fn nothing_carried(pages: usize) -> Vec<(i64, i64)> {
    vec![NOCARRY; pages]
}

impl Op {
    /// Quint: member
    pub(super) fn member(&self, p: usize) -> bool {
        self.records[p].bytes != NONE
    }
    /// Quint: newest
    fn newest(&self, drafts: &[Draft], p: usize) -> bool {
        self.member(p) && drafts[p] == self.records[p]
    }
    /// Quint: makesPage, of its record of `p`, where no old page depends on it
    fn makes(&self, p: usize) -> bool {
        makes_page(&self.records[p]) && !self.moves.iter().any(|&(dst, _)| dst == p)
    }
    /// Quint: owes
    pub(super) fn owes(&self, x: &State, s: &Sys) -> bool {
        s.pages.iter().enumerate().any(|(p, pg)| {
            let made = makes_page(&draft_entry(pg)) && !x.config.mutant("MMadeForgotten");
            self.member(p)
                && pg.held
                && pg.risk
                && !pg.conflict
                && (pg.ver == self.records[p].ver || made)
        })
    }
}

/// Quint: makesPage
fn makes_page(d: &Draft) -> bool {
    d.bytes != NONE && d.bytes != ABSENT && d.base == ABSENT
}

/// Quint: canDraft
pub(super) fn can_draft(s: &Sys) -> bool {
    s.owners.contains(&0) && s.draft_ok
}
/// Quint: retained
pub(super) fn retained(x: &State, p: usize) -> bool {
    x.s.ops.iter().any(|op| op.member(p) && op.owes(x, &x.s))
}
/// Quint: wantedDraft
pub(super) fn wanted_draft(x: &State, p: usize) -> Draft {
    let wanted = draft_entry(&x.s.pages[p]);
    if wanted.bytes == NONE && !x.config.mutant("MDropRetained") && retained(x, p) {
        x.s.drafts[p].clone()
    } else {
        wanted
    }
}
/// Quint: retire
pub(super) fn retire(x: &State, s: &mut Sys, p: usize) {
    let (gone, ops) =
        (s.ops.drain(..).collect::<Vec<_>>().into_iter()).partition::<Vec<_>, _>(|op| {
            op.member(p)
                && !op.owes(
                    x,
                    &Sys {
                        ops: vec![],
                        ..s.clone()
                    },
                )
        });
    s.ops = ops;
    let before = s.drafts.clone();
    for q in 0..before.len() {
        let theirs = gone.iter().any(|op| op.newest(&before, q));
        if theirs && (before[q].bytes == ABSENT || !s.pages[q].risk) {
            s.drafts[q] = nodraft();
        }
    }
}
/// Quint: newOps
pub(super) fn install_op(s: &mut Sys, moves: &BTreeMap<usize, usize>, footprint: &BTreeSet<usize>) {
    let record = |(p, pg): (usize, &Page)| {
        let member = footprint.contains(&p);
        member.then(|| draft_entry(pg)).unwrap_or_else(nodraft)
    };
    s.ops.push(Op {
        moves: moves.iter().map(|(&dst, &src)| (dst, src)).collect(),
        records: s.pages.iter().enumerate().map(record).collect(),
    });
}

impl Run<'_> {
    fn mutant(&self, name: &str) -> bool {
        self.x.config.mutant(name)
    }
    fn cut(&self) -> &str {
        let here = self.cut.filter(|c| c.at == self.n);
        here.map_or("none", |c| c.kind.as_str())
    }
    /// Quint: recoveredBase
    fn recovered_base(&self, p: usize, d: &Draft) -> Text {
        let now = self.s.disk[p];
        if self.mutant("MRB") && d.base == UNKNOWN {
            now
        } else if self.later.contains(&p) && now != ABSENT && now == d.base && d.bytes != d.base {
            UNKNOWN
        } else {
            d.base
        }
    }
    /// Quint: unchanged
    fn unchanged(&self, p: usize, d: &Draft) -> bool {
        self.recovered_base(p, d) == self.s.disk[p]
    }
    /// Quint: mayWrite
    fn may_write(&self, p: usize, d: &Draft) -> bool {
        d.bytes != ABSENT && (self.s.disk[p] == d.bytes || self.unchanged(p, d))
    }
    /// Quint: restoredBase, with `made`
    fn restored_base(&self, p: usize, d: &Draft) -> Text {
        let made = self.x.s.ops.iter().any(|op| op.makes(p));
        let saved = made
            && (self.may_write(p, d) || self.mutant("MMadeBlind"))
            && !self.mutant("MMadeWaits");
        match self.recovered_base(p, d) {
            // A page with no file: never written, or deleted elsewhere since.
            ABSENT if d.bytes != ABSENT && !saved && !self.mutant("MNewPageSaves") => UNKNOWN,
            base => base,
        }
    }
    fn clean(&mut self, p: usize, bytes: Text) {
        self.s.pages[p] = Page {
            held: true,
            buf: bytes,
            base: bytes,
            obs: bytes,
            ver: self.g.vc,
            ..nopage()
        };
    }

    /// Quint: startSave; false when the write failed.
    fn save(
        &mut self,
        p: usize,
        bytes: Text,
        accept: &[Text],
        carrier: Option<(usize, Text)>,
    ) -> bool {
        let here = self.cut().to_owned();
        self.n += 1;
        if let Some(c) = self
            .cut
            .filter(|c| here == "write" && self.s.disk[c.p] != c.v)
        {
            self.s.disk[c.p] = c.v;
            self.s.stable[c.p] = c.v;
            self.g.ext[c.p] = next(self.g.ext[c.p]);
        }
        if self.dead || here == "crash" {
            self.dead = true;
            return true;
        }
        let now = self.s.disk[p];
        let known = accept.contains(&now);
        let taken = now == ABSENT && bytes != ABSENT && self.s.claimed.contains(&p);
        let failed = here == "fail" || (!known && !self.mutant("MSettleBlind")) || taken;
        let beside = carrier.is_some_and(|(dst, text)| self.s.disk[dst] != text);
        self.g.vc = next(self.g.vc);
        let v = self.g.vc;
        if failed || (beside && !self.mutant("MSkipPrecheck")) {
            self.g.vc = next(v);
            self.clean(p, now);
            return !failed;
        }
        let synced = here != "late" && here != "unsynced";
        let (s, g) = (&mut self.s, &mut self.g);
        let unseen = now != bytes
            && !(g.seen[p].contains(&now)
                || g.op_read[p].contains(&now)
                || g.wrote[p].iter().any(|w| w.0 == now));
        let del = bytes == ABSENT && now != ABSENT;
        if del {
            s.trash[p].insert(now);
            g.removed[p].insert(now);
        }
        s.disk[p] = bytes;
        if synced && !self.x.config.weak {
            s.stable[p] = bytes;
            s.trash_stable[p] = s.trash[p].clone();
            if del {
                g.del_durable[p] = g.removed[p].clone();
            }
        }
        g.wrote[p].insert((bytes, v));
        if synced {
            g.promise[p] = ack(&g.promise[p], bytes, v, true, g.ext[p]);
        } else {
            g.vc = next(v);
        }
        for (bad, tag) in [
            (!known, "C-overwrote-external"),
            (unseen, "G-overwrote-unseen"),
            (beside, "start-removed-without-new-page"),
        ] {
            if bad {
                g.bad.insert(tag.into());
            }
        }
        self.clean(p, bytes);
        self.dead = here == "late";
        synced
    }

    /// Quint: settleOp
    fn settle(&mut self, op: &Op) {
        if self.dead || op.moves.is_empty() {
            return;
        }
        let drafts = self.x.s.drafts.clone();
        let ext = self.g.ext.clone();
        let may = |&(dst, _): &(usize, usize)| self.may_write(dst, &drafts[dst]);
        let mut go = self.cut() != "unread"
            && if self.mutant("MSettleAny") {
                op.moves.iter().any(may)
            } else {
                op.moves.iter().all(may)
            };
        for &(dst, _) in &op.moves {
            let d = &drafts[dst];
            go = go && self.save(dst, d.bytes, &[d.bytes, d.base], None);
        }
        let mut olds: Vec<_> = op.moves.iter().map(|&(dst, src)| (src, dst)).collect();
        olds.sort();
        for &(src, dst) in &olds {
            let d = &op.records[src];
            if go && op.newest(&drafts, src) && self.unchanged(src, d) {
                self.save(src, ABSENT, &[d.base], Some((dst, drafts[dst].bytes)));
            }
        }
        if self.dead {
            return;
        }
        for &(dst, src) in &op.moves {
            let text = drafts[dst].bytes;
            let old = op.newest(&drafts, src);
            let stands = old && self.s.disk[src] == text && text != ABSENT;
            if go || stands || self.mutant("MSettleDrop") {
                self.settled.insert(dst);
                // A text that is dropped stands on its old page: its promise now.
                let (disk, g) = (&self.s.disk, &mut self.g);
                let newer = |w: &(Text, i64)| w.0 == disk[dst] && w.1 > drafts[dst].ver;
                if disk[dst] != text
                    && disk[src] != text
                    && !g.wrote[dst].iter().any(newer)
                    && g.ext[dst] == ext[dst]
                {
                    g.bad.insert("start-dropped-text".into());
                }
                if !go && self.s.stable[src] == text {
                    let own = &mut g.promise[dst];
                    own.on = false;
                    g.promise[src] = Promise {
                        on: true,
                        bytes: text,
                        ver: g.vc,
                        saved: true,
                        ep: g.ext[src],
                    };
                }
            }
            if old && (go || !self.mutant("MSettleForgetsOld")) {
                self.settled.insert(src);
            }
        }
        let end = |p| op.moves.iter().any(|&(dst, src)| dst == p || src == p);
        let link = |p: &usize| !end(*p) && op.newest(&drafts, *p) && !makes_page(&op.records[*p]);
        for p in (0..drafts.len()).filter(link) {
            if (!go && !self.mutant("MSettleLinks")) || !self.unchanged(p, &op.records[p]) {
                self.settled.insert(p);
            }
        }
    }
}

/// Quint: launchCut. The operations are settled, every other draft becomes
/// its page's buffer, and the operations' records go.
pub(super) fn launch(x: &State, claim: bool, later: &[usize], cut: Option<&Cut>) -> Option<State> {
    if x.s.alive {
        return None;
    }
    let mut run = Run {
        x,
        s: x.s.clone(),
        g: x.g.clone(),
        n: 0,
        dead: false,
        later,
        cut,
        settled: BTreeSet::new(),
    };
    if claim && (run.s.owners.is_empty() || x.config.mutant("MDoubleOwner")) {
        run.s.owners.insert(0);
    }
    for op in &x.s.ops {
        run.settle(op);
    }
    if run.dead {
        let ghost = g_down(&run.g);
        let left = State {
            s: run.s,
            g: run.g,
            config: x.config.clone(),
        };
        return commit(x, down(&left), ghost, "crash");
    }
    let drop = can_draft(&run.s) && cut.is_none_or(|c| c.kind != "keep");
    let mut stays = vec![vec![false; x.s.pages.len()]; x.s.ops.len()];
    for p in 0..x.s.pages.len() {
        let d = &x.s.drafts[p];
        let back = d.bytes != NONE && !run.settled.contains(&p);
        let base = if back {
            run.restored_base(p, d)
        } else {
            d.base
        };
        let found = Draft { base, ..d.clone() };
        for (op, stays) in x.s.ops.iter().zip(&mut stays) {
            stays[p] = back && op.member(p) && (op.newest(&x.s.drafts, p) || makes_page(&found));
        }
        let theirs = (x.s.ops.iter().zip(&stays)).any(|(op, s)| op.newest(&x.s.drafts, p) || s[p]);
        let gone = drop && theirs;
        if back {
            let (s, g) = (&mut run.s, &mut run.g);
            g.vc = next(g.vc);
            s.pages[p] = Page {
                held: true,
                buf: d.bytes,
                base,
                obs: NONE,
                ver: g.vc,
                risk: true,
                typed: true,
                ..nopage()
            };
            if gone {
                s.drafts[p] = draft_entry(&s.pages[p]);
                g.wrote[p].insert((d.bytes, g.vc));
                g.promise[p] = ack(&g.promise[p], d.bytes, g.vc, false, 0);
            }
        } else if theirs {
            if gone {
                run.s.drafts[p] = nodraft();
            }
            // What a weak disk lost again after a save (R3), and the start
            // does not do once more, is no promise either.
            let lost = x.config.weak && run.s.disk[p] != run.g.promise[p].bytes;
            let pr = &mut run.g.promise[p];
            pr.on &= pr.saved && !lost;
        }
    }
    if drop {
        run.s.ops.clear();
        for stays in stays.iter().filter(|_| !x.config.mutant("MMadeOnce")) {
            // The oldest operation keeps a page of two.
            let kept = |p: &usize| stays[*p] && !run.s.ops.iter().any(|op| op.member(*p));
            let kept: BTreeSet<_> = (0..stays.len()).filter(kept).collect();
            if !kept.is_empty() {
                install_op(&mut run.s, &BTreeMap::new(), &kept);
            }
        }
    }
    run.s.alive = true;
    commit(x, run.s, run.g, "launch")
}

/// Quint: disjointMoves
pub(super) fn disjoint_moves(s: &Sys) -> bool {
    s.ops.iter().all(|op| {
        let mut ends = BTreeSet::new();
        (op.moves.iter()).all(|&(dst, src)| ends.insert(dst) && ends.insert(src))
    })
}
/// Quint: noMoves
pub(super) fn no_moves(s: &Sys) -> bool {
    s.ops.iter().all(|op| op.moves.is_empty())
}
/// Quint: retainedRecords
pub(super) fn retained_records(x: &State) -> bool {
    let s = &x.s;
    let kept = |op: &Op| (0..s.drafts.len()).all(|p| !op.member(p) || s.drafts[p].bytes != NONE);
    s.ops.iter().filter(|op| op.owes(x, s)).all(kept)
}

pub(super) fn other_owner(x: &State, claim: bool) -> Option<State> {
    let mut s = x.s.clone();
    if claim && s.owners.is_empty() {
        s.owners.insert(1);
    } else if claim || !s.owners.remove(&1) {
        return None;
    }
    commit(x, s, x.g.clone(), "owner")
}

pub(super) fn draft_store(x: &State, ok: bool) -> Option<State> {
    if !x.s.alive || !x.s.owners.contains(&0) || x.s.draft_ok == ok {
        return None;
    }
    let mut s = x.s.clone();
    s.draft_ok = ok;
    commit(x, s, x.g.clone(), "draftStore")
}

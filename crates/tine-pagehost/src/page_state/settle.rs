//! An operation's durable record, and what a start does with one a crash cut
//! off, in the Quint oracle.
use super::order::{as_made, gate_obligations, keeps, Obligations};
use super::*;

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
    fn receiver(&self, p: usize) -> bool {
        self.moves.iter().any(|&(dst, _)| dst == p)
    }
    fn source(&self, p: usize) -> bool {
        self.moves.iter().any(|&(_, src)| src == p)
    }
    /// Quint: versions
    fn versions(&self) -> Vec<i64> {
        let ver = |p| {
            if self.member(p) {
                self.records[p].ver
            } else {
                NONE
            }
        };
        (0..self.records.len()).map(ver).collect()
    }
    /// Quint: stillWrites
    fn still_writes(&self, x: &State, s: &Sys, p: usize) -> bool {
        let mut gates = s.gates.iter();
        x.config.mutant("MGivenUpOwes")
            || self.moves.is_empty()
            || gates.any(|gt| gt.open.contains(&p) && gt.vers[p] == self.records[p].ver)
    }
    /// Quint: owed
    fn owed(&self, x: &State, s: &Sys, p: usize) -> bool {
        let pg = &s.pages[p];
        let made = makes_page(&draft_entry(pg)) && !x.config.mutant("MMadeForgotten");
        self.member(p)
            && pg.held
            && pg.risk
            && !pg.conflict
            && pg.base != UNKNOWN
            && (pg.ver == self.records[p].ver || made)
            && self.still_writes(x, s, p)
    }
    /// Quint: looks
    fn looks(&self, x: &State, s: &Sys, p: usize) -> bool {
        let pg = &s.pages[p];
        let asks = pg.conflict && pg.base != UNKNOWN || s.drafts[p].base == UNKNOWN;
        let rests = s.carried[p] != NOCARRY || x.config.mutant("MGivenUpOwes");
        self.records[p].bytes == ABSENT
            && pg.held
            && pg.risk
            && pg.buf != ABSENT
            && !asks
            && (pg.base == UNKNOWN || rests)
    }
    /// Quint: owes
    pub(super) fn owes(&self, x: &State, s: &Sys) -> bool {
        (0..s.pages.len()).any(|p| self.owed(x, s, p) || self.looks(x, s, p))
    }
    /// Quint: carries1
    fn carries(&self, s: &mut Sys) {
        for &(dst, src) in self.moves.iter().filter(|&&(_, src)| s.pages[src].held) {
            s.carried[src] = (dst as i64, NONE);
        }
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
/// Quint: recorded
pub(super) fn recorded(ops: &[Op], p: usize) -> Draft {
    let of = ops
        .iter()
        .filter(|op| op.member(p))
        .map(|op| &op.records[p]);
    of.max_by_key(|d| d.ver).cloned().unwrap_or_else(nodraft)
}
/// Quint: takeOut
fn take_out(s: &mut Sys, gone: &[Op], left: &BTreeSet<usize>) {
    let before = s.drafts.clone();
    for q in (0..before.len()).filter(|q| !left.contains(q)) {
        let theirs = gone.iter().any(|op| op.newest(&before, q));
        if theirs && !s.pages[q].risk {
            s.drafts[q] = recorded(&s.ops, q);
        }
    }
}
/// Quint: retire
pub(super) fn retire(x: &State, s: &mut Sys, p: usize) {
    let now = s.clone();
    let (gone, ops) = (s.ops.drain(..)).partition(|op| op.member(p) && !op.owes(x, &now));
    s.ops = ops;
    take_out(s, &gone, &BTreeSet::new());
}
/// Quint: absorb
fn absorb(x: &State, s: &mut Sys, over: impl Fn(&Op) -> bool) {
    let (gone, ops): (Vec<_>, Vec<_>) = s.ops.drain(..).partition(over);
    let owed = |p: usize| {
        let still = |op: &Op| op.newest(&s.drafts, p) || makes_page(&draft_entry(&s.pages[p]));
        !ops.iter().any(|op| op.member(p)) && gone.iter().any(|op| op.owed(x, s, p) && still(op))
    };
    let left: BTreeSet<_> = (0..s.pages.len()).filter(|&p| owed(p)).collect();
    if !left.is_empty() && !x.config.mutant("MMadeOnce") {
        let record = |p| Some(recorded(&gone, p)).filter(|_| left.contains(&p));
        s.ops.push(Op {
            moves: BTreeSet::new(),
            records: (0..s.pages.len())
                .map(|p| record(p).unwrap_or_else(nodraft))
                .collect(),
        });
    }
    s.ops.extend(ops);
    take_out(s, &gone, &left);
}
/// Quint: install
pub(super) fn install(
    x: &State,
    s: &mut Sys,
    moves: &BTreeMap<usize, usize>,
    footprint: &BTreeSet<usize>,
) {
    let record = |(p, pg): (usize, &Page)| {
        let member = footprint.contains(&p);
        member.then(|| draft_entry(pg)).unwrap_or_else(nodraft)
    };
    let op = Op {
        moves: moves.iter().map(|(&dst, &src)| (dst, src)).collect(),
        records: s.pages.iter().enumerate().map(record).collect(),
    };
    op.carries(s);
    s.ops.push(op.clone());
    if !x.config.mutant("MTwoRecords") {
        absorb(x, s, |o| *o != op && footprint.iter().any(|&p| o.member(p)));
    }
}
/// Quint: ended
pub(super) fn ended(g: &mut Ghost, before: &[Draft], after: &[Draft]) {
    for (q, (before, after)) in before.iter().zip(after).enumerate() {
        if before.bytes == ABSENT && *after == nodraft() && !g.promise[q].saved {
            g.promise[q] = end_promise(&g.promise[q], g.promise[q].ver);
        }
    }
}

/// One start's look at the pages: `later`, whose file was written after their
/// draft (s3.6), and `unread`, which cannot be read now.
struct Look<'a> {
    x: &'a State,
    later: &'a [usize],
    unread: &'a BTreeSet<usize>,
}

impl Look<'_> {
    /// Quint: recoveredBase
    fn recovered_base(&self, p: usize, d: &Draft) -> Text {
        let now = self.x.s.disk[p];
        let since = self.later.contains(&p) && now != ABSENT;
        if self.x.config.mutant("MRB") && d.base == UNKNOWN {
            now
        } else if self.x.texts.is_some() && d.base == d.bytes && d.bytes != ABSENT {
            let there = !self.unread.contains(&p) && now == d.bytes;
            [UNKNOWN, d.base][there as usize]
        } else if since && (self.unread.contains(&p) || now == d.base && d.bytes != d.base) {
            UNKNOWN
        } else {
            d.base
        }
    }
    /// Quint: unchanged
    fn unchanged(&self, p: usize, d: &Draft) -> bool {
        self.unread.contains(&p) || self.recovered_base(p, d) == self.x.s.disk[p]
    }
    /// Quint: mayWrite
    fn may_write(&self, p: usize, d: &Draft) -> bool {
        d.bytes != ABSENT && (self.x.s.disk[p] == d.bytes || self.unchanged(p, d))
    }
    /// Quint: goes, of an operation with moves
    fn goes(&self, op: &Op) -> bool {
        let may = |&(dst, _): &(usize, usize)| self.may_write(dst, &self.x.s.drafts[dst]);
        !op.moves.is_empty()
            && if self.x.config.mutant("MSettleAny") {
                op.moves.iter().any(may)
            } else {
                op.moves.iter().all(may)
            }
    }
    /// Quint: answered, over the pages as their newest records hold them
    fn answered(&self, held: &Sys, op: &Op) -> BTreeSet<usize> {
        if op.moves.is_empty() {
            return BTreeSet::new();
        }
        let (go, s, mutant) = (self.goes(op), held, |m| self.x.config.mutant(m));
        let (vers, read) = (op.versions(), |p| !self.unread.contains(&p));
        let dropped = |&&(dst, src): &&(usize, usize)| {
            let stands = if mutant("MKeepsNew") {
                s.disk[src] == s.pages[dst].buf
            } else {
                keeps(self.x, s, &vers, src)
            };
            mutant("MSettleDrop") || as_made(s, &vers, dst) && read(src) && stands
        };
        let news = op.moves.iter().filter(dropped).map(|m| m.0);
        let rest = (0..s.drafts.len()).filter(|&p| {
            let kept = go || mutant(["MSettleLinks", "MSettleForgetsOld"][op.source(p) as usize]);
            let d = &op.records[p];
            as_made(s, &vers, p)
                && !op.receiver(p)
                && !makes_page(d)
                && (read(p) && s.disk[p] == d.bytes
                    || mutant("MStartSkips") && !self.unchanged(p, d)
                    || !kept)
        });
        rest.chain(news.filter(|_| !go)).collect()
    }
}

/// Quint: resumed
fn resumed(s: &Sys, op: &Op) -> Gate {
    let owed = |&p: &usize| {
        let pg = &s.pages[p];
        op.member(p) && pg.held && !(op.source(p) && pg.buf != ABSENT)
    };
    Gate {
        moves: op.moves.clone(),
        vers: op.versions(),
        open: (0..s.pages.len()).filter(owed).collect(),
    }
}

/// Quint: launchUnread. It asks about every recorded rename and merge, and
/// every page whose newest draft still has something to do is held again.
pub(super) fn launch(
    x: &State,
    claim: bool,
    later: &[usize],
    unread: &BTreeSet<usize>,
) -> Option<State> {
    if x.s.alive {
        return None;
    }
    let look = Look { x, later, unread };
    let mutant = |m| x.config.mutant(m);
    let (mut s, mut g) = (x.s.clone(), x.g.clone());
    s.alive = true;
    if claim && (s.owners.is_empty() || mutant("MDoubleOwner")) {
        s.owners.insert(0);
    }
    let going: Vec<_> = x.s.ops.iter().filter(|op| look.goes(op)).collect();
    for (p, d) in
        x.s.drafts
            .iter()
            .enumerate()
            .filter(|(_, d)| d.bytes != NONE)
    {
        s.pages[p] = Page {
            held: true,
            buf: d.bytes,
            base: d.base,
            obs: NONE,
            ver: d.ver,
            risk: true,
            typed: true,
            ..nopage()
        };
    }
    let answered = x.s.ops.iter().flat_map(|op| look.answered(&s, op));
    let done: BTreeSet<_> = answered.collect();
    for (p, d) in x.s.drafts.iter().enumerate() {
        if d.bytes == NONE || done.contains(&p) {
            s.pages[p] = nopage();
            continue;
        }
        let made = |op: &Op| makes_page(&op.records[p]) && !op.receiver(p);
        let saved = going.iter().any(|op| op.receiver(p))
            || x.s.ops.iter().any(made)
                && (look.may_write(p, d) || mutant("MMadeBlind"))
                && !mutant("MMadeWaits");
        if saved {
            continue;
        }
        s.pages[p].base = if makes_page(d) && !mutant("MNewPageSaves") {
            // A page with no file: never written, or deleted elsewhere.
            UNKNOWN
        } else {
            look.recovered_base(p, d)
        };
    }
    g.obl = Obligations::new();
    for op in &going {
        op.carries(&mut s);
        let gate = resumed(&s, op);
        g.obl.extend(gate_obligations(&gate));
        let removes = |src: usize| s.pages[src].held && s.pages[src].buf == ABSENT;
        for &(dst, src) in &op.moves {
            if x.s.disk[src] != ABSENT && removes(src) {
                g.renamed.insert((src, dst));
            }
        }
        if !mutant("MNotBusy") {
            s.gates.push(gate);
        }
    }
    if can_draft(&s) {
        // An operation that stops is no rename any more: what else it makes, it still writes.
        let mut over = vec![];
        for op in s.ops.iter_mut().filter(|op| !look.goes(op)) {
            if !op.moves.is_empty() || mutant("MMadeOnce") {
                op.moves.clear();
                over.push(op.records.clone());
            }
        }
        absorb(x, &mut s, |op| over.contains(&op.records));
    }
    for &p in &done {
        // What a weak disk lost again after a save (R3), and nothing saves
        // once more, is no promise either.
        let pr = &mut g.promise[p];
        pr.on &= pr.saved && !(x.config.weak && x.s.disk[p] != pr.bytes);
    }
    for op in x.s.ops.iter().filter(|op| !look.goes(op)) {
        for &(dst, src) in op.moves.iter().filter(|(dst, _)| done.contains(dst)) {
            // A new page that is dropped leaves its text on its old page: its promise now.
            let text = x.s.disk[src];
            if !op.newest(&x.s.drafts, dst) || text == ABSENT || text != op.records[src].base {
                g.bad.insert("start-dropped-text".into());
            }
            if x.s.stable[src] == text {
                g.promise[dst].on = false;
                g.promise[src] = Promise {
                    on: true,
                    bytes: text,
                    ver: g.vc,
                    saved: true,
                    ep: g.ext[src],
                };
            }
        }
    }
    commit(x, s, g, "launch")
}

/// Quint: oneRecord
pub(super) fn one_record(s: &Sys) -> bool {
    (0..s.pages.len()).all(|p| s.ops.iter().filter(|op| op.member(p)).count() <= 1)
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

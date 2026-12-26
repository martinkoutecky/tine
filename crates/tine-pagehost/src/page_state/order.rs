//! Quint s3.2: a rename's in-run write order (gates), its ghost obligations
//! and the two invariants checked beside the guarantee.
use super::*;

/// (page, dep, ver, dst): page's save waits until dep publishes ver.
pub(super) type Obligations = BTreeSet<(usize, usize, i64, usize)>;

/// Quint: gates1
fn gates1(x: &State, gt: &Gate, k: usize) -> bool {
    let receiver = |p| gt.moves.iter().any(|&(dst, _)| dst == p);
    let source = |p| gt.moves.iter().any(|&(_, src)| src == p);
    gt.open.contains(&k)
        && !receiver(k)
        && !(x.config.mutant("MRF") && !source(k))
        && (gt.open.iter().copied().any(receiver)
            || (source(k) && gt.open.iter().any(|&p| !source(p)) && !x.config.mutant("MRD")))
}

/// Quint: gateObligations
pub(super) fn gate_obligations(gt: &Gate) -> Obligations {
    let receiver = |p| gt.moves.iter().any(|&(dst, _)| dst == p);
    let source = |p| gt.moves.iter().any(|&(_, src)| src == p);
    let mut obligations = BTreeSet::new();
    for &(dst, src) in &gt.moves {
        for &p in gt.open.iter().filter(|&&p| !receiver(p)) {
            if gt.open.contains(&dst) {
                obligations.insert((p, dst, gt.vers[dst], dst));
            }
            if gt.open.contains(&src) && !source(p) {
                obligations.insert((src, p, gt.vers[p], dst));
            }
        }
    }
    obligations
}
/// Quint: gated
pub(super) fn gated(x: &State, k: usize) -> bool {
    x.s.gates.iter().any(|gt| gates1(x, gt, k))
}
/// Quint: touches
pub(super) fn touches(x: &State, ks: &BTreeSet<usize>) -> bool {
    x.s.gates
        .iter()
        .any(|gt| ks.iter().any(|&k| gt.vers[k] != NONE))
}
/// Quint: partner (None for NONE)
pub(super) fn partner(s: &Sys, k: usize) -> Option<usize> {
    let open = s.gates.iter().filter(|gt| gt.open.contains(&k));
    let mut moves = open.flat_map(|gt| &gt.moves);
    moves.find(|&&(dst, _)| dst == k).map(|&(_, src)| src)
}
/// Quint: asMade
pub(super) fn as_made(s: &Sys, vers: &[i64], q: usize) -> bool {
    vers[q] != NONE && vers[q] == s.pages[q].ver
}
/// Quint: keeps
pub(super) fn keeps(x: &State, s: &Sys, vers: &[i64], src: usize) -> bool {
    let there = s.disk[src] != ABSENT || x.config.mutant("MGiveUpGone");
    let untyped = as_made(s, vers, src) || x.config.mutant("MGiveUpTyped");
    s.pages[src].held && s.pages[src].base == s.disk[src] && untyped && there
}
/// Quint: givenUp, with the pages madeWith names
pub(super) fn given_up(x: &State, k: usize) -> Vec<usize> {
    let s = &x.s;
    let runs = |gt: &&Gate| gt.open.contains(&k) && gt.moves.iter().any(|&(dst, _)| dst == k);
    let Some(gt) = s.gates.iter().find(runs) else {
        return vec![];
    };
    let made =
        |q: usize| q != k && s.pages[q].held && dirty(&s.pages[q]) && as_made(s, &gt.vers, q);
    let stands = |src: usize| keeps(x, s, &gt.vers, src);
    (0..s.pages.len())
        .filter(|&q| !x.config.mutant("MGiveUpOne") && made(q) && partner(s, q).is_none_or(stands))
        .collect()
}
/// Quint: discharge
pub(super) fn discharge(s: &mut Sys, q: usize, ver: i64, bytes: Text) {
    s.carried[q] = (NONE, NONE);
    for (_, text) in s.carried.iter_mut().filter(|(dst, _)| *dst == q as i64) {
        *text = bytes;
    }
    for gt in &mut s.gates {
        if gt.vers[q] != NONE && ver >= gt.vers[q] {
            gt.open.remove(&q);
        }
    }
    s.gates.retain(|gt| !gt.open.is_empty());
}
/// Quint: tookDisk and tookPromise, at the next version
pub(super) fn discard_page(x: &State, s: &mut Sys, g: &mut Ghost, p: usize) {
    let (pg, d, pr) = (s.pages[p].clone(), x.s.disk[p], g.promise[p].clone());
    g.vc = next(g.vc);
    let hold = pg.risk && (d == pg.buf || d == x.s.drafts[p].bytes) && !x.config.mutant("MDE");
    let live = pr.on && !(pr.saved && g.ext[p] > pr.ep);
    if !(live && pr.bytes == d) {
        g.promise[p] = end_promise(&pr, g.vc);
    }
    s.pages[p] = Page {
        buf: d,
        base: d,
        ver: g.vc,
        obs: d,
        conflict: false,
        risk: hold,
        typed: false,
        ..pg
    };
}
/// Quint: ends
fn ends(x: &State, gt: &Gate, k: usize) -> bool {
    gt.open.contains(&k)
        && gt.moves.iter().any(|&(dst, _)| dst == k)
        && !x.config.mutant("MGiveUpOne")
}
/// Quint: discarded
pub(super) fn discarded(x: &State, s: &mut Sys, k: usize) {
    s.carried[k] = (NONE, NONE);
    for gt in &mut s.gates {
        if ends(x, gt, k) {
            gt.open.clear();
            for &(_, src) in &gt.moves {
                s.carried[src] = (NONE, NONE);
            }
        }
        gt.open.remove(&k);
    }
    s.gates.retain(|gt| !gt.open.is_empty());
}
/// Quint: oblPublished
pub(super) fn obl_published(obl: &mut Obligations, q: usize, ver: i64) {
    obl.retain(|o| !(o.1 == q && ver >= o.2));
}
/// Quint: oblDiscarded
pub(super) fn obl_discarded(x: &State, obl: &mut Obligations, k: usize) {
    let ended = |dst| {
        let mut gates = x.s.gates.iter().filter(|gt| ends(x, gt, k));
        gates.any(|gt| gt.moves.iter().any(|&(d, _)| d == dst))
    };
    obl.retain(|o| !(o.0 == k || o.1 == k || ended(o.3)));
}
/// Quint: unrename
pub(super) fn unrename(renamed: &mut BTreeSet<(usize, usize)>, ks: &[usize]) {
    renamed.retain(|r| !(ks.contains(&r.0) || ks.contains(&r.1)));
}
/// The save-start ghost check (flush, flushDel).
pub(super) fn started(g: &mut Ghost, p: usize) {
    g.order_ok = g.order_ok && !g.obl.iter().any(|o| o.0 == p);
}
/// Quint: orderHolds
pub(super) fn order_holds(x: &State) -> bool {
    x.g.order_ok && x.s.owners.len() <= 1
}
/// Quint: renameResolves
pub(super) fn rename_resolves(x: &State) -> bool {
    (x.g.renamed.iter()).all(|r| x.s.disk[r.0] != ABSENT || x.s.disk[r.1] != ABSENT)
}

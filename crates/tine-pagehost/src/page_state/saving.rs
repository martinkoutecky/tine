//! Save and draft transitions of the Quint oracle.
use super::*;

/// Quint: observe
pub(super) fn observe(x: &State, p: usize) -> Option<State> {
    let pg = &x.s.pages[p];
    let d = x.s.disk[p];
    let v1 = next(x.g.vc);
    let nw = table(x, pg, d, v1);
    if !x.s.alive || !pg.held || locked(x, p) {
        return None;
    }
    if nw == *pg {
        return None;
    }
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    if nw.ver == v1 {
        g.vc = v1;
    }
    s.pages[p] = nw;
    commit(x, s, g, "observe")
}
/// Quint: flush
pub(super) fn flush(x: &State, p: usize) -> Option<State> {
    let pg = &x.s.pages[p];
    if !x.s.alive
        || x.s.job.on
        || !pg.held
        || pg.conflict
        || pg.buf == ABSENT
        || !dirty(pg)
        || gated(x, p)
    {
        return None;
    }
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    s.job = Job {
        on: true,
        p,
        bytes: pg.buf,
        base: pg.base,
        ver: pg.ver,
        phase: 1,
        ep: 0,
    };
    started(&mut g, p);
    commit(x, s, g, "flush")
}
/// Quint: check
pub(super) fn check(x: &State) -> Option<State> {
    let j = &x.s.job;
    if !x.s.alive || !j.on || j.phase != 1 {
        return None;
    }
    let p = j.p;
    let d = x.s.disk[p];
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    let (dst, text) = s.carried[p];
    let beside = text != NONE && s.disk[dst as usize] != text;
    let name = if d != j.base && !x.config.mutant("MC") && !x.config.mutant("MC1") {
        let v1 = next(g.vc);
        let nw = table(x, &s.pages[p], d, v1);
        if nw.ver == v1 {
            g.vc = v1;
        }
        s.pages[p] = nw;
        s.job = nojob();
        if x.config.mutant("MCV") {
            discharge(&mut s, p, j.ver, j.bytes);
        }
        "mismatch"
    } else if beside && !x.config.mutant("MSkipPrecheck") {
        obl_discarded(x, &mut g.obl, p);
        discarded(x, &mut s, p);
        if j.bytes == ABSENT {
            discard_page(x, &mut s, &mut g, p);
        } else {
            s.pages[p].base = UNKNOWN;
            s.pages[p] = table(x, &s.pages[p], d, next(g.vc));
        }
        s.job = nojob();
        "beside"
    } else {
        s.job.phase = 2;
        g.guard = d == j.base;
        g.order_ok &= !beside;
        "check"
    };
    commit(x, s, g, name)
}
/// Quint: rename
pub(super) fn rename(x: &State) -> Option<State> {
    let j = &x.s.job;
    if !x.s.alive || !j.on || j.phase != 2 {
        return None;
    }
    let p = j.p;
    let violates = !x.g.guard || (x.s.disk[p] != j.base && !x.config.r1);
    let unseen = x.g.guard
        && j.bytes != j.base
        && !(x.g.seen[p].contains(&j.base)
            || x.g.wrote[p].iter().any(|w| w.0 == j.base)
            || x.g.op_read[p].contains(&j.base));
    let overwrites = j.bytes != ABSENT
        && j.bytes != j.base
        && x.g.doomed.get(p) == Some(&j.base)
        && x.s.disk[p] == j.base
        && !x.s.trash[p].contains(&j.base);
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    let del = j.bytes == ABSENT && x.s.disk[p] != ABSENT;
    if del {
        if !x.config.mutant("MDT") {
            s.trash[p].insert(x.s.disk[p]);
        }
        g.removed[p].insert(x.s.disk[p]);
    }
    s.disk[p] = j.bytes;
    if x.texts.is_some() {
        s.pages[p].base = j.bytes;
    }
    s.job.phase = 3;
    s.job.ep = g.ext[p];
    if x.config.mutant("MPR") {
        discharge(&mut s, p, j.ver, j.bytes);
    }
    g.guard = false;
    g.wrote[p].insert((j.bytes, j.ver));
    if violates {
        g.bad.insert("C-overwrote-external".into());
    }
    if unseen {
        g.bad.insert("G-overwrote-unseen".into());
    }
    if overwrites {
        g.bad.insert("D-overwrote-deleted".into());
    }
    commit(x, s, g, "rename")
}
/// Quint: dirSync
pub(super) fn dir_sync(x: &State, ok: bool) -> Option<State> {
    let j = &x.s.job;
    if !x.s.alive || !j.on || j.phase != 3 {
        return None;
    }
    let p = j.p;
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    if ok && !x.config.weak && s.disk[p] == j.bytes {
        s.stable[p] = s.disk[p];
        if !x.config.mutant("MTS") {
            s.trash_stable[p] = s.trash[p].clone();
        }
        if j.bytes == ABSENT {
            g.del_durable[p] = g.removed[p].clone();
        }
    }
    s.pages[p] = if !ok && x.config.mutant("MRE") {
        Page {
            base: j.bytes,
            typed: false,
            risk: false,
            ..s.pages[p].clone()
        }
    } else {
        on_reply(
            x,
            &s.pages[p],
            if ok { "Published" } else { "Uncertain" },
            j.bytes,
        )
    };
    s.job = nojob();
    if ok {
        g.promise[p] = ack(&g.promise[p], j.bytes, j.ver, true, j.ep);
        obl_published(&mut g.obl, p, j.ver);
    }
    // s3.2: Published is the witness (MPR took it at the file step; MCV at any end).
    if (ok && !x.config.mutant("MPR")) || x.config.mutant("MCV") {
        discharge(&mut s, p, j.ver, j.bytes);
    }
    commit(x, s, g, "dirSync")
}
/// Quint: saveFail
pub(super) fn save_fail(x: &State) -> Option<State> {
    let j = &x.s.job;
    if !x.s.alive || !j.on || j.phase > 2 {
        return None;
    }
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    s.pages[j.p] = on_reply(x, &s.pages[j.p], "Failed", j.bytes);
    s.job = nojob();
    g.guard = false;
    if x.config.mutant("MCV") {
        discharge(&mut s, j.p, j.ver, j.bytes);
    }
    if x.config.mutant("MFailEnds") {
        for p in (0..s.drafts.len()).filter(|&p| retained(x, p)) {
            s.drafts[p] = nodraft();
        }
        s.gates.clear();
        s.ops.clear();
    }
    commit(x, s, g, "saveFail")
}
/// Quint: draftSync
pub(super) fn draft_sync(x: &State, p: usize) -> Option<State> {
    let mut e = wanted_draft(x, p);
    if x.config.mutant("MBD") && e.base == UNKNOWN {
        e.base = x.s.disk[p];
    }
    if !x.s.alive || !can_draft(&x.s) || x.s.drafts[p] == e {
        return None;
    }
    let mut s = x.s.clone();
    let mut g = x.g.clone();
    if e.bytes != NONE {
        g.wrote[p].insert((e.bytes, e.ver));
        g.promise[p] = ack(&g.promise[p], e.bytes, e.ver, false, 0);
    } else {
        retire(x, &mut s, p);
    }
    ended(&mut g, &x.s.drafts, &s.drafts);
    if e.bytes == NONE && !x.config.mutant("MDropRetained") {
        e = recorded(&s.ops, p);
    }
    s.drafts[p] = e;
    commit(x, s, g, "draftWrite")
}

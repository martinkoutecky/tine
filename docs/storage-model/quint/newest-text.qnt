// Which text of one page is the newest, and has it reached the disk?
// One page, its window, the page host, one recovery record, the kept texts, one file. The rule is in
// docs/storage-contract.md, the code in crates/tine-pagehost/src/page_host/newest.rs. Two pages: newest-text-pairs.qnt.
//
//   quint run --backend typescript --invariant all_ --max-samples 20000 --max-steps 40 newest-text.qnt
//   mutants (each must be found): replace MUTANT = "none" by base | newpage | nokept | unsynced | dropstuck | askonce |
//   stalekey
//
// A STATE is a content that stood somewhere at some time: `id` is unique, `txt` its text (0: no file). Two states can have one text
// (an older text put back). `anc(id)` is every state it was written on. Newer means: written on the other. Nothing else orders them.
module newest_text {
  pure val MUTANT = "none"

  type State = { id: int, txt: int }
  // `over`: the mark of the file a record was made over. A file's mark is new each time anybody writes it, also with an old text.
  type Draft = { st: State, base: State, over: int }

  var anc: int -> Set[int]
  var nx: int
  var fresh: State            // the newest text in the window
  var age: int                // ticks since a text in the window was not safe
  var host: { st: State, base: State, over: int, held: bool, dirty: bool, conflict: bool }
  var file: State
  var mark: int
  var dur: { st: State, mark: int }   // what a power cut leaves
  var rec: Set[Draft]                   // none or one
  var kept: Set[State]
  var stuck: bool                     // the page host is inside a disk step that does not end
  var broken: bool                    // records cannot be written or removed
  var alive: bool
  var safe: Set[int]                  // ghost: typed a second ago or more
  var thrown: Set[int]                // ghost: the user threw it away
  var wrong: bool                     // ghost: Tine put a text over one that was written on it
  var claimed: Set[int]               // ghost: Tine said "saved"

  pure val NONE: State = { id: 0, txt: 0 }
  def newer(a: int, b: int): bool = a == b or anc.get(a).contains(b)

  action init = all {
    anc' = Map(0 -> Set(), 1 -> Set(0)), nx' = 2,
    nondet absent = oneOf(Set(true, false))
    val f = if (absent) NONE else { id: 1, txt: 1 }
    all {
      file' = f, mark' = if (absent) 0 else 1, dur' = { st: f, mark: if (absent) 0 else 1 }, fresh' = f,
      host' = { st: f, base: f, over: if (absent) 0 else 1, held: true, dirty: false, conflict: false },
    },
    age' = 0, rec' = Set(), kept' = Set(), stuck' = false, broken' = false, alive' = true,
    safe' = Set(), thrown' = Set(), wrong' = false, claimed' = Set(),
  }

  // ---- the user types. The host takes it unless it is stuck in a disk step (then it waits in the window).
  action typeText = all {
    alive, nx < 18, host.held,
    val s = { id: nx, txt: nx }
    all {
      anc' = anc.put(nx, anc.get(fresh.id).union(Set(fresh.id))), nx' = nx + 1, fresh' = s,
      host' = if (stuck) host else { ...host, st: s, dirty: true },
      age' = if (age == 0) 1 else age,
      file' = file, mark' = mark, dur' = dur, rec' = rec, kept' = kept, stuck' = stuck, broken' = broken, alive' = alive,
      safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
    }
  }

  // A key typed on the file's text before the text the host holds arrived in the window: kept beside it, and the user is asked.
  action typeStale = all {
    alive, not(stuck), nx < 18, host.held, host.dirty, fresh == host.st, age == 0,
    val s = { id: nx, txt: nx }
    all {
      anc' = anc.put(nx, anc.get(file.id).union(Set(file.id))), nx' = nx + 1,
      host' = if (MUTANT == "stalekey") { ...host, st: s } else { ...host, conflict: true },
      fresh' = if (MUTANT == "stalekey") s else fresh,
      kept' = if (MUTANT == "stalekey") kept else kept.union(Set(s)), safe' = safe.union(Set(s.id)),
    },
    age' = age, file' = file, mark' = mark, dur' = dur, rec' = rec, stuck' = stuck, broken' = broken, alive' = alive,
    thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }

  // The host takes what waited in the window.
  action take = all {
    alive, not(stuck), fresh != host.st, host.held,
    host' = { ...host, st: fresh, dirty: true },
    anc' = anc, nx' = nx, fresh' = fresh, age' = age, file' = file, mark' = mark, dur' = dur, rec' = rec, kept' = kept,
    stuck' = stuck, broken' = broken, alive' = alive, safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }

  // Everywhere a text can be found again after the window is gone.
  def places(f: State, r: Set[Draft], k: Set[State]): Set[int] =
    Set(f.id).union(r.map(x => x.st.id)).union(k.map(x => x.id))
  def holds(f: State, r: Set[Draft], k: Set[State], t: int): bool = places(f, r, k).exists(p => newer(p, t))

  // A second passes. A text that no synced file, record or kept text holds by then goes to the kept texts (the window's rule; its own lock).
  action tick = all {
    alive, age > 0,
    val need = not(holds(if (MUTANT == "unsynced") file else dur.st, rec, kept, fresh.id))
    val k = if (need and MUTANT != "nokept") kept.filter(x => not(anc.get(fresh.id).contains(x.id))).union(Set(fresh)) else kept
    all {
      kept' = k, age' = 0, safe' = safe.union(Set(fresh.id)),
      anc' = anc, nx' = nx, fresh' = fresh, host' = host, file' = file, mark' = mark, dur' = dur, rec' = rec,
      stuck' = stuck, broken' = broken, alive' = alive, thrown' = thrown, wrong' = wrong, claimed' = claimed,
    }
  }

  // ---- the host
  action record = all {
    alive, not(stuck), not(broken), host.dirty,
    // A page the user is asked about records no mark (-1; in the code its base is Unknown): its text is not known to be newer,
    // however often it is recorded.
    rec' = Set({ st: host.st, base: host.base, over: if (host.conflict and MUTANT != "askonce") -1 else mark }),
    anc' = anc, nx' = nx, fresh' = fresh, age' = age, host' = host, file' = file, mark' = mark, dur' = dur, kept' = kept,
    stuck' = stuck, broken' = broken, alive' = alive, safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }
  // The guarded replace: only over the base's text. `publish` is before the directory sync, `sync` proves it and says "saved".
  action save = all {
    alive, not(stuck), host.held, host.dirty, not(host.conflict),
    if (file.txt == host.base.txt or file.txt == host.st.txt) all {
      wrong' = (wrong or (host.st.txt != file.txt and newer(file.id, host.st.id))),
      file' = host.st, mark' = nx, nx' = nx + 1, anc' = anc.put(nx, Set()),
      host' = { ...host, base: host.st, over: nx, dirty: false },
      claimed' = claimed,
      fresh' = fresh, age' = age, kept' = kept,
    } else if (file.txt == 0) all {
      // Deleted elsewhere while Tine runs: as at a start. What the window typed since goes to the same entry.
      host' = { st: file, base: file, over: mark, held: true, dirty: false, conflict: false }, fresh' = file, age' = 0,
      kept' = kept.filter(x => not(newer(fresh.id, x.id))).union(Set(fresh)),
      wrong' = wrong, file' = file, mark' = mark, nx' = nx, anc' = anc, claimed' = claimed,
    } else all {
      host' = { ...host, conflict: true },
      wrong' = wrong, file' = file, mark' = mark, nx' = nx, anc' = anc, claimed' = claimed,
      fresh' = fresh, age' = age, kept' = kept,
    },
    dur' = dur, rec' = rec, stuck' = stuck, broken' = broken, alive' = alive,
    safe' = safe, thrown' = thrown,
  }
  action sync = all {
    alive, not(stuck), dur.mark != mark,
    dur' = { st: file, mark: mark }, claimed' = claimed.union(Set(file.id)),
    // A kept text the disk now has is dropped, never before.
    kept' = kept.filter(x => not(newer(file.id, x.id))),
    anc' = anc, nx' = nx, fresh' = fresh, age' = age, host' = host, file' = file, mark' = mark, rec' = rec,
    stuck' = stuck, broken' = broken, alive' = alive, safe' = safe, thrown' = thrown, wrong' = wrong,
  }
  // A record goes once its text is durably on the page, or the host holds nothing unsaved.
  action unrecord = all {
    alive, not(broken), not(stuck), rec != Set(), not(host.dirty), not(host.conflict),
    MUTANT == "dropstuck" or dur.mark == mark,
    rec' = Set(),
    anc' = anc, nx' = nx, fresh' = fresh, age' = age, host' = host, file' = file, mark' = mark, dur' = dur, kept' = kept,
    stuck' = stuck, broken' = broken, alive' = alive, safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }

  // ---- the user chooses. In both the record goes first; when it cannot, Tine says so and nothing is thrown away.
  action keepMine = all {
    alive, not(stuck), host.held, host.conflict, nx < 18,
    val s = { id: nx, txt: nx }
    all {
      anc' = anc.put(nx, anc.get(host.st.id).union(anc.get(file.id)).union(Set(host.st.id, file.id))), nx' = nx + 1,
      host' = { ...host, st: s, base: file, over: mark, dirty: true, conflict: false }, fresh' = s, age' = 1,
      file' = file, mark' = mark, dur' = dur, rec' = rec, kept' = kept, stuck' = stuck, broken' = broken, alive' = alive,
      safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
    }
  }
  action useDisk = all {
    alive, not(stuck), not(broken), host.held, host.conflict,
    thrown' = thrown.union(Set(host.st.id, fresh.id)), rec' = Set(),
    host' = { st: file, base: file, over: mark, held: true, dirty: false, conflict: false }, fresh' = file, age' = 0,
    anc' = anc, nx' = nx, file' = file, mark' = mark, dur' = dur, kept' = kept.filter(x => x.id != host.st.id and x.id != fresh.id),
    stuck' = stuck, broken' = broken, alive' = alive, safe' = safe, wrong' = wrong, claimed' = claimed,
  }
  action throwKept = all {
    alive, not(stuck), not(broken), kept != Set(), not(host.dirty), not(host.conflict),
    // A text a window or page still holds is not listed: there, the page's own choice decides.
    nondet k = oneOf(kept)
    all {
      not(newer(fresh.id, k.id)), not(newer(host.st.id, k.id)),
      kept' = kept.filter(x => x.id != k.id), rec' = rec.filter(r => r.st.id != k.id), thrown' = thrown.union(Set(k.id)),
      age' = age, fresh' = fresh, host' = host,
      anc' = anc, nx' = nx, file' = file, mark' = mark, dur' = dur, stuck' = stuck, broken' = broken, alive' = alive,
      safe' = safe, wrong' = wrong, claimed' = claimed,
    }
  }

  // ---- outside: another device writes a text, puts back the text of the record's base, or deletes the page.
  action outside = all {
    nx < 18,
    nondet what = oneOf(Set("new", "back", "delete"))
    val txt = if (what == "new") nx else if (what == "delete") 0 else rec.fold(1, (_, r) => r.base.txt)
    all {
      txt != file.txt,
      file' = { id: nx, txt: txt }, anc' = anc.put(nx, anc.get(file.id).union(Set(file.id))),
      mark' = if (txt == 0) 0 else nx, nx' = nx + 1,
      dur' = { st: { id: nx, txt: txt }, mark: if (txt == 0) 0 else nx },
      // A clean page follows the file; a dirty one learns of it at its save.
      host' = if (alive and not(host.dirty) and not(host.conflict) and not(stuck) and fresh == host.st)
                { ...host, st: { id: nx, txt: txt }, base: { id: nx, txt: txt }, over: if (txt == 0) 0 else nx } else host,
      fresh' = if (alive and not(host.dirty) and not(host.conflict) and not(stuck) and fresh == host.st) { id: nx, txt: txt } else fresh,
      age' = age, rec' = rec, kept' = kept, stuck' = stuck, broken' = broken, alive' = alive,
      safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
    }
  }
  action trouble = all {
    alive,
    nondet s = oneOf(Set(true, false))
    nondet b = oneOf(Set(true, false))
    all { stuck' = s, broken' = b },
    anc' = anc, nx' = nx, fresh' = fresh, age' = age, host' = host, file' = file, mark' = mark, dur' = dur, rec' = rec,
    kept' = kept, alive' = alive, safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }

  // ---- the end and the next start
  action die = all {
    alive,
    nondet power = oneOf(Set(true, false))
    all {
      file' = if (power) dur.st else file, mark' = if (power) dur.mark else mark,
      dur' = dur,   // a dead process makes no rename durable
    },
    alive' = false, stuck' = false, broken' = false, age' = 0,
    anc' = anc, nx' = nx, fresh' = fresh, host' = host, rec' = rec, kept' = kept,
    safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }
  // The one rule. `file == rec`: nothing to do. The very file it was typed over: the record is newer. No file there now: a kept text.
  // Anything else: nobody knows, both stay and the user is asked. (The prototype does the kept text only for a record made over no file.)
  action start = all {
    not(alive),
    val clean = { st: file, base: file, over: mark, held: true, dirty: false, conflict: false }
    val asIs = { h: clean, k: kept.filter(k => not(newer(dur.st.id, k.id))), r: rec }
    val found = rec.fold(asIs, (acc, r) => {
      val same = if (MUTANT == "base") r.base.txt == file.txt else r.over == mark and r.base.txt == file.txt
      if (r.st.txt == file.txt) acc
      else if (file.txt == 0 and not(MUTANT == "newpage" and same)) { h: clean, k: kept.union(Set(r.st)), r: Set() }
      else {
        h: { st: r.st, base: r.base, over: r.over, held: true, dirty: true, conflict: not(same) }, k: kept, r: rec
      }
    })
    all { host' = found.h, fresh' = found.h.st, kept' = found.k, rec' = found.r },
    alive' = true, stuck' = false, broken' = false, age' = 0,
    anc' = anc, nx' = nx, file' = file, mark' = mark, dur' = dur,
    safe' = safe, thrown' = thrown, wrong' = wrong, claimed' = claimed,
  }

  action step = any { typeText, typeStale, take, tick, record, save, sync, unrecord, keepMine, useDisk, throwKept, outside, trouble, die, start }

  // ---- requirements
  // 1. A text typed a second ago or more is found again, or a text written on it is, or the user threw it away.
  val noLoss = safe.forall(t => or {
    thrown.exists(x => newer(x, t)), holds(file, rec, kept, t),
    // while Tine runs, the page it shows counts too
    alive and host.held and (newer(host.st.id, t) or newer(fresh.id, t)),
  })
  // 2. Tine never puts a text over a newer one (a deletion counts). A text that is neither older nor newer is caught by the base check.
  val noOlder = not(wrong)
  // 3. What Tine called saved is on the disk, or something written on it is.
  val savedIsTrue = claimed.forall(t => newer(dur.st.id, t))
  // 4. What the user threw away does not come back.
  val goneStays = kept.forall(k => not(thrown.contains(k.id)))
  val all_ = noLoss and noOlder and savedIsTrue and goneStays

  // The runs reach what they are about.
  val seenAsked = not(alive and host.conflict and nx > 6)
  val seenKept = not(alive and kept.size() > 1)
}

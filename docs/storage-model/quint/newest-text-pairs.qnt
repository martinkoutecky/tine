// Renames and block moves over two pages, beside `newest-text.qnt` (one page).
//
//   quint run --backend typescript --invariant all_ --max-samples 20000 --max-steps 40 newest-text-pairs.qnt
//   mutants (each must be found): replace MUTANT = "none" by blindremove | refusedmoves | comesback | dropearly
//
// Page 0 is the old page of a rename, or the page blocks are moved out of; page 1 is the new page, or the receiver. A page's
// content is the set of blocks on it; every block is typed once, so a block that is nowhere any more is lost text, and a block
// on both pages was put there twice. A MARK is new each time anybody writes a file, also with an old text; 0 is "no file".
module newest_text_pairs {
  pure val MUTANT = "none"
  pure val PAGES = Set(0, 1)

  type Blocks = Set[int]
  type File = { on: Blocks, mark: int }
  // What the host holds for a page: its text, the file it stands on, and whether the user is asked.
  type Held = { on: Blocks, base: Blocks, over: int, dirty: bool, asked: bool }
  type Draft = { on: Blocks, base: Blocks, over: int }
  // The operation's record: `seen` is the file of page 0 the operation was planned on; `left` its text after a move.
  // `open`: page 0 still has to change; lapsed or done otherwise.
  type Op = { kind: str, open: bool, seen: int, left: Blocks, goes: Blocks, to: Draft }

  var file: int -> File
  var disk: int -> File            // what a power cut leaves
  var held: int -> Held
  var rec: int -> Set[Draft]       // none or one
  var op: Set[Op]                  // none or one
  var running: Set[Op]             // the operation as the host holds it, also when it could not be recorded
  var kept: Set[Blocks]
  var nx: int
  var broken: bool
  var alive: bool
  var typed: Blocks                // ghost: every block that is recorded or was saved: it may not be lost
  var thrown: Blocks               // ghost: the user, here or elsewhere, removed it
  var gone: Set[int]               // ghost: pages deleted elsewhere and not made again by the user
  var wrong: bool                  // ghost: a start or a save did what nobody could know to be right

  pure def clean(f: File): Held = { on: f.on, base: f.on, over: f.mark, dirty: false, asked: false }

  action init = all {
    file' = Map(0 -> { on: Set(1, 2), mark: 1 }, 1 -> { on: Set(), mark: 0 }),
    disk' = Map(0 -> { on: Set(1, 2), mark: 1 }, 1 -> { on: Set(), mark: 0 }),
    held' = Map(0 -> clean({ on: Set(1, 2), mark: 1 }), 1 -> clean({ on: Set(), mark: 0 })),
    rec' = Map(0 -> Set(), 1 -> Set()), op' = Set(), running' = Set(), kept' = Set(), nx' = 3,
    broken' = false, alive' = true, typed' = Set(1, 2), thrown' = Set(), gone' = Set(), wrong' = false,
  }

  action typeText = all {
    alive, nx < 14,
    nondet p = oneOf(PAGES)
    all {
      held' = held.set(p, { ...held.get(p), on: held.get(p).on.union(Set(nx)), dirty: true }),
      gone' = gone.exclude(Set(p)),
    },
    nx' = nx + 1,
    file' = file, disk' = disk, rec' = rec, op' = op, running' = running, kept' = kept, broken' = broken, alive' = alive,
    typed' = typed, thrown' = thrown, wrong' = wrong,
  }

  // The user renames page 0 to 1, or moves one block. Without a record a rename is refused and a move too (nothing changes).
  action operate = all {
    alive, running == Set(), nx < 14, not(held.get(0).asked), not(held.get(1).asked), not(held.get(0).dirty),
    held.get(0).over != 0, held.get(0).over == file.get(0).mark,
    nondet kind = oneOf(Set("rename", "move"))
    nondet b = oneOf(held.get(0).on.union(Set(0)))
    val goes = if (kind == "rename") held.get(0).on else Set(b)
    val left = held.get(0).on.exclude(goes)
    val into = { on: held.get(1).on.union(goes), base: held.get(1).base, over: held.get(1).over }
    val o = { kind: kind, open: true, seen: file.get(0).mark, left: left, goes: goes, to: into }
    all {
      b != 0,
      kind == "move" or (held.get(1).over == 0 and not(held.get(1).dirty) and file.get(1).mark == 0),
      // A record can be on the disk although its writing was called failed: then the operation is refused.
      nondet reached = oneOf(Set(true, false))
      all {
        op' = if (broken and not(reached)) op else Set(o),
        // It is the newer record of page 1, which holds all that an earlier one held.
        rec' = if (broken and not(reached)) rec else rec.set(1, Set()),
        running' = if (broken) running else Set(o),
        wrong' = wrong,
        held' = if (broken) held
          else held.set(1, { ...held.get(1), on: into.on, dirty: true })
                   .set(0, if (kind == "move") { ...held.get(0), on: left } else held.get(0)),
      },
    },
    gone' = if (broken) gone else gone.exclude(Set(1)),
    file' = file, disk' = disk, kept' = kept, nx' = nx, broken' = broken, alive' = alive, typed' = typed,
    thrown' = thrown,
  }

  action record = all {
    alive, not(broken),
    nondet p = oneOf(PAGES)
    val h = held.get(p)
    all {
      h.dirty,
      rec' = rec.set(p, Set({ on: h.on, base: h.base, over: if (h.asked) -1 else h.over })),
      typed' = typed.union(h.on),
    },
    file' = file, disk' = disk, held' = held, op' = op, running' = running, kept' = kept, nx' = nx, broken' = broken,
    alive' = alive, thrown' = thrown, gone' = gone, wrong' = wrong,
  }

  // The guarded save. Page 0 of an open rename has no text of its own to save unless the user typed under the old name.
  action save = all {
    alive, nx < 40,
    nondet p = oneOf(PAGES)
    val h = held.get(p)
    val f = file.get(p)
    all {
      h.dirty, not(h.asked),
      // A page blocks leave waits for the page they go to.
      p == 1 or not(running.exists(o => o.open and o.kind == "move")),
      if (f.on == h.base or f.on == h.on) all {
        file' = file.set(p, { on: h.on, mark: nx }),
        held' = held.set(p, { on: h.on, base: h.on, over: nx, dirty: false, asked: false }),
        typed' = typed,
        wrong' = (wrong or gone.contains(p)),
        kept' = kept, gone' = gone, rec' = rec,
      } else if (f.mark == 0) all {
        // Deleted elsewhere while Tine runs: as at a start.
        held' = held.set(p, clean(f)), kept' = kept.union(Set(h.on)), typed' = typed.union(h.on),
        file' = file, wrong' = wrong, gone' = gone, rec' = rec.set(p, Set()),
      } else all {
        held' = held.set(p, { ...h, asked: true }),
        file' = file, wrong' = wrong, kept' = kept, gone' = gone, typed' = typed, rec' = rec,
      },
      nx' = nx + 1,
    },
    disk' = disk, op' = op, running' = running, broken' = broken, alive' = alive, thrown' = thrown,
  }
  action sync = all {
    alive,
    nondet p = oneOf(PAGES)
    all { disk.get(p) != file.get(p), disk' = disk.set(p, file.get(p)), typed' = typed.union(file.get(p).on) },
    file' = file, held' = held, rec' = rec, op' = op, running' = running, kept' = kept, nx' = nx, broken' = broken,
    alive' = alive, thrown' = thrown, gone' = gone, wrong' = wrong,
  }

  // The second half: the new page is durably saved, so the old file goes (rename), or page 0 may be saved without the block.
  // Only the very file the operation saw. Any other: the removal lapses, and nothing of page 0 is touched.
  action finish = all {
    alive, running.exists(o => o.open),
    val o = running.fold({ kind: "", open: false, seen: 0, left: Set(), goes: Set(), to: { on: Set(), base: Set(), over: 0 } }, (_, x) => x)
    val safe = not(held.get(1).dirty) and disk.get(1) == file.get(1) and file.get(1).mark != 0
      and o.to.on.subseteq(file.get(1).on.union(thrown))
    all {
      safe or MUTANT == "dropearly",
      val same = file.get(0).mark == o.seen or MUTANT == "blindremove"
      if (o.kind == "rename" and same) all {
        file' = file.set(0, { on: Set(), mark: 0 }), disk' = disk.set(0, { on: Set(), mark: 0 }),
        // Text typed under the old name meanwhile makes that page anew.
        held' = held.set(0, if (held.get(0).dirty) { ...held.get(0), base: Set(), over: 0, on: held.get(0).on.exclude(file.get(0).on) }
          else clean({ on: Set(), mark: 0 })),
        kept' = kept,
      } else all { file' = file, disk' = disk, held' = held, kept' = kept },
    },
    running' = running.map(x => { ...x, open: false }), op' = op.map(x => { ...x, open: false }),
    rec' = rec, nx' = nx, broken' = broken, alive' = alive, typed' = typed, thrown' = thrown, gone' = gone, wrong' = wrong,
  }
  // The operation's record goes when nothing of it is owed; its texts are on the disk or in a page's own record.
  action forget = all {
    alive, not(broken), op.exists(o => not(o.open)), not(held.get(1).dirty), disk.get(1) == file.get(1),
    op' = Set(), running' = Set(),
    file' = file, disk' = disk, held' = held, rec' = rec, kept' = kept, nx' = nx, broken' = broken, alive' = alive,
    typed' = typed, thrown' = thrown, gone' = gone, wrong' = wrong,
  }
  // A page's own record goes once its text is durably on the page.
  action unrecord = all {
    alive, not(broken),
    nondet p = oneOf(PAGES)
    all {
      rec.get(p) != Set(), not(held.get(p).dirty), not(held.get(p).asked), disk.get(p) == file.get(p),
      rec' = rec.set(p, Set()),
    },
    file' = file, disk' = disk, held' = held, op' = op, running' = running, kept' = kept, nx' = nx, broken' = broken,
    alive' = alive, typed' = typed, thrown' = thrown, gone' = gone, wrong' = wrong,
  }

  // The user answers the question about a page: both texts, or the file. "The file" throws the held text away; an operation
  // that would still bring it ends with it.
  action answer = all {
    alive, not(broken),
    nondet p = oneOf(PAGES)
    nondet mine = oneOf(Set(true, false))
    val h = held.get(p)
    val f = file.get(p)
    all {
      h.asked,
      held' = if (mine) held.set(p, { on: h.on.union(f.on), base: f.on, over: f.mark, dirty: true, asked: false })
        else held.set(p, clean(f)),
      thrown' = if (mine) thrown else thrown.union(h.on.exclude(f.on)),
      rec' = if (mine) rec else rec.set(p, Set()),
      op' = if (mine) op else Set(), running' = if (mine) running else Set(),
      gone' = if (mine) gone.exclude(Set(p)) else gone,
    },
    file' = file, disk' = disk, kept' = kept, nx' = nx, broken' = broken, alive' = alive, typed' = typed, wrong' = wrong,
  }

  // Another device deletes a page, writes a block on it, or puts the same text there again. It has seen every block on it.
  action outside = all {
    nx < 14,
    nondet p = oneOf(PAGES)
    nondet what = oneOf(Set("delete", "write", "again"))
    val f = file.get(p)
    val now = if (what == "delete") { on: Set(), mark: 0 }
      else if (what == "write") { on: f.on.union(Set(nx)), mark: nx } else { on: f.on, mark: nx }
    all {
      f.mark != 0,
      file' = file.set(p, now), disk' = disk.set(p, now),
      typed' = typed.union(now.on),
      thrown' = if (what == "delete") thrown.union(f.on) else thrown,
      gone' = if (what == "delete") gone.union(Set(p)) else gone,
      held' = if (alive and not(held.get(p).dirty) and not(held.get(p).asked)) held.set(p, clean(now)) else held,
    },
    nx' = nx + 1, rec' = rec, op' = op, running' = running, kept' = kept, broken' = broken, alive' = alive, wrong' = wrong,
  }
  action trouble = all {
    alive, broken' = not(broken),
    file' = file, disk' = disk, held' = held, rec' = rec, op' = op, running' = running, kept' = kept, nx' = nx, alive' = alive,
    typed' = typed, thrown' = thrown, gone' = gone, wrong' = wrong,
  }

  action die = all {
    alive,
    nondet power = oneOf(Set(true, false))
    file' = if (power) disk else file,
    alive' = false, broken' = false, running' = Set(),
    disk' = disk, held' = held, rec' = rec, op' = op, kept' = kept, nx' = nx, typed' = typed, thrown' = thrown,
    gone' = gone, wrong' = wrong,
  }

  // The one rule at a start, for the newest record of a page. `knows` is whether the record is known to be newer than the file.
  pure def settled(f: File, r: Draft, knows: bool, unfinished: bool): { h: Held, keep: bool } =
    if (r.on == f.on and f.mark != 0) { h: { ...clean(f), dirty: true }, keep: false }
    else if (f.mark == 0 and not(unfinished)) { h: clean(f), keep: true }
    else if (knows) { h: { on: r.on, base: r.base, over: r.over, dirty: true, asked: false }, keep: false }
    else { h: { on: r.on, base: r.base, over: -1, dirty: true, asked: true }, keep: false }

  action start = all {
    not(alive),
    val none = { kind: "", open: false, seen: 0, left: Set(), goes: Set(), to: { on: Set(), base: Set(), over: 0 } }
    val o = op.fold(none, (_, x) => x)
    val old = file.get(0)
    // The receiver's text: its own later record, else the operation's.
    val own1 = rec.get(1)
    val r1 = if (own1 != Set()) own1 else if (op != Set()) Set(o.to) else Set()
    // A rename whose old page is the file it saw was not finished: its new page never stood durably without that.
    val unfinished = o.kind == "rename" and o.open and (old.mark == o.seen or MUTANT == "comesback")
    // A move is known only when the block has left page 0, in its file or its own record.
    val hasLeft = MUTANT == "refusedmoves" or old.on == o.left or rec.get(0).exists(r => r.on == o.left)
    val knows1 = r1.exists(r => r.over == file.get(1).mark and (own1 != Set() or o.kind != "move" or hasLeft))
    val one = r1.fold({ h: clean(file.get(1)), keep: false }, (_, r) =>
      settled(file.get(1), r, knows1 and r.over != -1, unfinished and r.over == 0))
    val zero = rec.get(0).fold({ h: clean(old), keep: false }, (_, r) => settled(old, r, r.over == old.mark, false))
    val k0 = if (zero.keep) rec.get(0).map(r => r.on) else Set()
    val k1 = if (one.keep) r1.map(r => r.on) else Set()
    // The removal lapses when the old page has another file, or the new page is gone although it had been saved.
    val lapses = (old.mark != o.seen and MUTANT != "blindremove") or one.keep
    all {
      held' = Map(0 -> zero.h, 1 -> one.h), kept' = kept.union(k0).union(k1),
      rec' = Map(0 -> if (zero.keep) Set() else rec.get(0), 1 -> if (one.keep) Set() else own1),
      op' = if (lapses and one.keep) Set() else op.map(x => { ...x, open: x.open and not(lapses) }),
      running' = if (one.h.asked or lapses) Set() else op,
      // Nobody asked: a block that page 0 still has must not be put on page 1 as well, and no deleted page may come back.
      wrong' = or {
        wrong,
        o.kind == "move" and own1 == Set() and one.h.dirty and not(one.h.asked) and one.h.on != file.get(1).on
          and o.goes.intersect(one.h.on).intersect(old.on) != Set() and rec.get(0) == Set(),
        gone.exists(p => if (p == 0) zero.h.dirty and not(zero.h.asked)
          else one.h.dirty and not(one.h.asked) and not(unfinished and old.mark == o.seen)),
      },
      // Nobody can tell a rename cut off after its new page was saved from one cut off before; it is finished, as decided.
      gone' = if (unfinished and one.h.dirty) gone.exclude(Set(1)) else gone,
    },
    alive' = true, broken' = false,
    // A start syncs the folders of the pages it has records of, before anything of a record goes.
    disk' = if (op == Set() and rec.get(0) == Set() and rec.get(1) == Set()) disk else file,
    file' = file, nx' = nx, typed' = typed, thrown' = thrown,
  }

  action step = any { typeText, operate, record, save, sync, finish, forget, unrecord, answer, outside, trouble, die, start }

  def everywhere: Blocks = PAGES.map(p => file.get(p).on).flatten().union(kept.flatten())
    .union(PAGES.map(p => rec.get(p).map(r => r.on).flatten()).flatten()).union(op.map(o => o.to.on).flatten())
    .union(if (alive) PAGES.map(p => held.get(p).on).flatten() else Set())
  // 1. A block that was recorded, saved or written elsewhere is found again, or somebody removed it.
  val noLoss = typed.subseteq(everywhere.union(thrown))
  // 2. No start and no save does what nobody can know: a cut-off move is not half made, a deleted page does not come back.
  val noGuess = not(wrong)
  val all_ = noLoss and noGuess

  // The runs reach what they are about (each must be found violated).
  val seenFinished = not(op.exists(o => o.kind == "rename" and not(o.open)) and file.get(0).mark == 0)
  val seenAskedMove = not(alive and held.get(1).asked and op.exists(o => o.kind == "move"))
  val seenKept = not(kept.size() > 0 and op.size() > 0)
}

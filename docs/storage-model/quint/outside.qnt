// Another program changes a page while its text is typed (2026-12-26): what is joined, and when.
//
// The storage model (storage-s36.qnt) has opaque texts, so it can only say that two of them are apart. Here a text
// is a few blocks, each empty (0) or holding a value nobody else ever writes, and three of them are compared:
// `before`, the file as Tine last knew it; `page`, what the user has; `file`. Nothing is joined when a write is
// seen. When the save is due and the file is not `before`, the three are joined block by block; a block both
// changed is asked about, and only that one. The save waits until the file has stood still, or the page's text has
// waited long enough. `before` is Tine's own text from the moment its rename succeeds.
//
// The program is any: it reads the file, and writes what it read with one block changed, removed or added, at once
// or in two parts, soon or long after it read. A crash can come at every step.
// Assumed: a second part follows within STILL and nobody closes Tine just then; text not waiting for a file can be
// lost by a crash before its record is written (storage-s36.qnt says when).
//
// python3 outside.py: every property holds over random runs, and each MUTANT breaks the one named beside it.
module outside {
  pure val MUTANT: str = "none"
  pure val B = Set(0, 1, 2)
  pure val STILL = 2
  pure val LONGEST = 5
  type Text = int -> int

  var file: Text
  var page: Text
  var before: Text
  var asks: Set[int]                       // the blocks the page asks about
  var alive: bool
  var rec: { on: bool, page: Text, before: Text }
  // A program at work: what it will have written, and the blocks already written (none: it has only read).
  var prog: { on: bool, text: Text, done: Set[int], cut: bool }   // cut: Tine replaced the file it was writing
  var quiet: int                           // since a program last wrote
  var held: int                            // since the first unsaved text
  var fresh: int                           // the next value
  // What must be true, kept apart from the rules above.
  var mine: int -> int                     // what the user put into a block, until it is in the file or given up
  var gone: Set[int]                       // values a program took out
  var ours: bool                           // nobody wrote the file since Tine did
  var bad: Set[str]

  pure val EMPTY: Text = B.mapBy(_ => 0)
  pure val NONE = -1

  // One block of the three texts: what the page gets, and whether both changed it.
  pure def one(b: int, m: int, t: int): { v: int, asks: bool } =
    if (m == t or t == b) { v: m, asks: false }
    else if (m == b) { v: if (MUTANT == "KeepsRemoved" and t == 0) m else t, asks: false }
    else { v: m, asks: MUTANT != "NeverAsks" }

  def dirty = page != before
  def waits = held < LONGEST and quiet < STILL and MUTANT != "NoWait"

  action init = all {
    file' = Map(0 -> 1, 1 -> 2, 2 -> 0), page' = Map(0 -> 1, 1 -> 2, 2 -> 0), before' = Map(0 -> 1, 1 -> 2, 2 -> 0),
    asks' = Set(), alive' = true, rec' = { on: false, page: EMPTY, before: EMPTY },
    prog' = { on: false, text: EMPTY, done: Set(), cut: false },
    quiet' = STILL, held' = 0, fresh' = 3,
    mine' = B.mapBy(_ => NONE), gone' = Set(), ours' = false, bad' = Set(),
  }

  action keepUser = all { mine' = mine, gone' = gone, ours' = ours, bad' = bad }
  action keepProgram = all { file' = file, prog' = prog, quiet' = quiet }

  // The user changes a block, or empties it. Text that waits for a file is recorded at once.
  action types(b: int, v: int): bool = all { alive, v != page.get(b),
    val now = page.set(b, v)
    all { page' = now, rec' = if (now == before) { ...rec, on: false }
        else if (file != before and MUTANT != "NoRecord") { on: true, page: now, before: before } else rec },
    mine' = mine.set(b, if (v == before.get(b)) NONE else v), fresh' = fresh + 1,
    before' = before, asks' = asks, alive' = alive, held' = if (dirty) held else 0,
    gone' = gone, ours' = ours, bad' = bad, keepProgram }

  // A page nobody typed in takes the file as it is, half-written or not.
  action sees = all { alive, not(dirty), file != before,
    page' = file, before' = file, rec' = { ...rec, on: false },
    asks' = asks, alive' = alive, held' = held, fresh' = fresh, keepUser, keepProgram }

  // Text that waits for a file is recorded as soon as the file is seen, too.
  action records = all { alive, dirty, MUTANT != "NoRecord",
    rec' = { on: true, page: page, before: before },
    page' = page, before' = before, asks' = asks, alive' = alive, held' = held, fresh' = fresh, keepUser, keepProgram }

  // The save is due: a file that is still `before` is replaced, any other joined.
  action saves = all { alive, dirty, asks == Set(), not(waits),
    // Where a page's text has waited long enough, no second part is on its way (assumed).
    quiet >= STILL or prog.done == Set() or MUTANT == "NoWait",
    if (file == before or MUTANT == "Overwrites") all {
      file' = page, before' = if (MUTANT == "LateBefore") before else page, page' = page, asks' = asks,
      prog' = { ...prog, cut: prog.cut or prog.done != Set() }, quiet' = quiet,
      bad' = bad.union(if (B.exists(b => file.get(b) != before.get(b) and page.get(b) != file.get(b))) Set("overwrote what it had not seen") else Set())
                .union(if (B.exists(b => gone.contains(page.get(b)) and file.get(b) != page.get(b))) Set("brought back") else Set()),
      rec' = { ...rec, on: false }, mine' = B.mapBy(_ => NONE), ours' = true }
    else all {
      val got = B.mapBy(b => one(before.get(b), page.get(b), file.get(b)))
      val now = B.mapBy(b => got.get(b).v)
      val was = B.mapBy(b => if (got.get(b).asks) before.get(b) else file.get(b))
      all { page' = now, asks' = B.filter(b => got.get(b).asks), before' = was,
        rec' = { on: now != was and MUTANT != "NoRecord", page: now, before: was },
        bad' = bad.union(if (B.exists(b => got.get(b).asks and (ours or mine.get(b) == NONE or before.get(b) == file.get(b))))
          Set("asked what one side changed") else Set())
          .union(if (B.exists(b => not(got.get(b).asks) and Set(before.get(b), page.get(b), file.get(b)).size() == 3))
          Set("chose for the user") else Set()) },
      file' = file, prog' = prog, quiet' = quiet, ours' = ours,
      // What both put there is in the file.
      mine' = B.mapBy(b => if (page.get(b) == file.get(b)) NONE else mine.get(b)) },
    alive' = alive, held' = held, fresh' = fresh, gone' = gone }

  // The user answers for the blocks asked about: mine, or the file's.
  action answers(keepMine: bool): bool = all { alive, asks != Set(),
    val now = B.mapBy(b => if (asks.contains(b) and not(keepMine)) file.get(b) else page.get(b))
    val was = B.mapBy(b => if (asks.contains(b)) file.get(b) else before.get(b))
    // The user saw those blocks of the file, and only those.
    all { page' = now, before' = was, rec' = { on: now != was, page: now, before: was } },
    mine' = B.mapBy(b => if (asks.contains(b) and not(keepMine)) NONE else mine.get(b)),
    asks' = Set(), alive' = alive, held' = 0, fresh' = fresh, gone' = gone, ours' = ours, bad' = bad, keepProgram }

  // A program reads the file, to change, remove or add one block.
  action reads(b: int, v: int): bool = all { not(prog.on), v != file.get(b),
    prog' = { on: true, text: file.set(b, v), done: Set(), cut: false }, fresh' = fresh + 1,
    file' = file, quiet' = quiet, page' = page, before' = before, asks' = asks, alive' = alive, rec' = rec, held' = held, keepUser }

  // It writes the blocks up to `last`; the others are not in the file yet.
  action writes(last: int): bool = all { prog.on, B.exists(b => b <= last and not(prog.done.contains(b))),
    val done = B.filter(b => b <= last)
    val now = B.mapBy(b => if (done.contains(b)) prog.text.get(b) else 0)
    val whole = done == B
    all {
      // What it writes into a file Tine has replaced goes nowhere.
      file' = if (prog.cut) file else now,
      quiet' = 0,
      prog' = { ...prog, on: not(whole), done: if (whole) Set() else done },
      bad' = bad.union(if (prog.cut) Set("lost a second part") else Set()),
      // Taken out: a value that stood in the file, read by the program or not.
      gone' = if (not(whole)) gone
        else gone.union(B.filter(b => before.get(b) != now.get(b)).map(b => before.get(b))).exclude(Set(0)).exclude(now.keys().map(b => now.get(b))),
    },
    mine' = mine, ours' = false,
    // The file changed under a question: the next save asks again, about what is so then.
    asks' = Set(), before' = before, page' = page, alive' = alive, fresh' = fresh, held' = held,
    rec' = if (dirty and alive and MUTANT != "NoRecord") { on: true, page: page, before: before } else rec }

  // Time. The second part of a write follows within STILL (assumed).
  action passes = all { quiet < STILL or (dirty and held < LONGEST), prog.done == Set() or quiet + 1 < STILL,
    quiet' = if (quiet < STILL) quiet + 1 else quiet, held' = if (dirty) held + 1 else 0,
    file' = file, prog' = prog, page' = page, before' = before, asks' = asks, alive' = alive, rec' = rec, fresh' = fresh, keepUser }

  // Killed while its text waits for a file, or with nothing unsaved.
  action killed = all { alive, not(dirty) or file != before,
    alive' = false, page' = EMPTY, before' = EMPTY, asks' = Set(), rec' = rec, held' = 0, fresh' = fresh, keepUser, keepProgram }
  action starts = all { not(alive),
    alive' = true, page' = if (rec.on) rec.page else file, before' = if (rec.on) rec.before else file,
    asks' = Set(), rec' = rec, held' = 0, fresh' = fresh, keepUser, keepProgram }

  action step = {
    nondet b = B.oneOf()
    nondet v = Set(0, fresh).oneOf()
    nondet mineStays = Set(true, false).oneOf()
    any { types(b, v), sees, records, saves, saves, answers(mineStays), reads(b, v), writes(b), writes(2), passes, passes, killed, starts } }

  // ================================================================ what must be true
  // What the user put into a block is there: in the page, or in its record. (An emptied block: it is not back.)
  val kept: bool = B.forall(b => mine.get(b) == NONE
    or mine.get(b) == (if (alive) page.get(b) else if (rec.on) rec.page.get(b) else file.get(b)))
  val safe: bool = kept and bad == Set()

  // Each is reached (their negations are violated).
  val wAsks: bool = asks == Set()
  val wJoined: bool = not(alive and asks == Set() and gone != Set() and B.exists(b => mine.get(b) > 0 and before.get(b) == file.get(b)) and before == file)
}

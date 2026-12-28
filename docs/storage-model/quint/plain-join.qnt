// What was typed on an older text of a page is joined with the one it has now ("A version names one text" in
// docs/storage-contract.md), also while a program is half-way through its write, and in a window that closes and opens
// again. The model goes further than the code: it also joins a file that another program changed under unsaved text
// (`source`, `again`, `older`, `carried`), which the code asks about.
// One page of the host when Tine never asks. A text is the set of its lines; `join` is what docs/block-text-model/lean/Join.lean proves of
// the real one, line by line: gone is what one side removed, the rest and what each side wrote stands.
// A window and the host talk by messages: sent, applied and answered are three steps, and anything can happen between.
module plain_join {
  type Text = Set[int]
  type Named = { ver: int, text: Text }
  // by: who made the NEXT text of it. "again": Tine, which made your earlier changes again in a program's text.
  type Old = { text: Text, by: str }
  type Mail = { took: int, page: Named }               // took: the version that names the text the window had sent; -1: no answer
  // on: `ver` is what the window says it types on, `text` (a ghost) the text it really had then.
  type Window = { open: bool, text: Text, on: Named, busy: bool, composing: bool, out: List[Named], mail: List[Mail], hold: List[Named] }
  type State = {
    there: bool, file: Text, carried: bool,            // carried: made elsewhere, brought by a program that looks before it writes
    rest: List[Text], reader: List[Text],              // a write under way has this to come; a program holds what it read
    up: bool, buf: Text, ver: int, base: Text,         // base: the last text of the file the host took or wrote
    made: Text, older: List[Old],                      // made: the last remembered text; before it the older ones, oldest first
    record: List[{ text: Text, base: Text }], kept: Text, notice: bool,
    win: int -> Window, names: int -> { on: Named, way: List[Named] },  // the two texts the host keeps for a window
    // ghosts: typed by you and not cut by you; those that must be on the page; written by a program and removed by
    // nobody since; cut by you; removed by a carried text, no other program having written since.
    fresh: int, typed: Text, must: Text, wrote: Text, cuts: Text, removed: Text,
    // Lines of your text that left your page only because the program had not written them yet.
    vanished: Text,
    late: List[Named], reloads: int                    // sends of a window that was loaded anew since; how often that was
  }
  const WINDOW: str     // "own": a window takes a version only together with its text; "client": as Tine did before
  const TAKE: str       // a text is taken before the file has stood still: "none" of yours is unsaved or remembered, "any"
  const SIDE: str       // the program's side of a join when a window sends: "whole", never half a text; "any", also half of one
  const WAIT: bool      // the host saves only over a file that has stood still
  const REMEMBER: bool  // older texts are remembered
  const REMAKE: bool    // only your changes are made again, not those of other programs
  const CARRIED: bool   // a carried text is known as such
  const PROOF: bool     // a line that first came with a later text rules out the texts before it
  const MAX: int
  const WINDOWS: Set[int]  // the windows of one host: one; with two, half a text can take lines off the page for a while
  var s: State

  pure def join(b: Text, m: Text, t: Text): Text = b.intersect(m).intersect(t).union(m.exclude(b)).union(t.exclude(b))
  val dirty = s.buf != s.base
  val still = s.rest == []
  val seen = s.older.append({ text: s.made, by: "program" })
  val last = s.older.length()
  val yours = dirty or s.older.indices().exists(i => s.older[i].by != "program")
  def putBack(f: Text): bool = s.older.indices().exists(i => s.older[i].text == f)

  // Which text (the index in `seen`) the program had read. A line of the file that first came with a later text proves
  // that it had read that text or a newer one; of those the nearest, of equals the newest. Exactly an older one was put
  // back; a carried one was made from the text in the file, which is the last, or the one before it while what Tine made
  // again is not saved yet.
  def firstCame(x: int): int = seen.indices().fold(last, (a, i) => if (seen[i].text.contains(x) and i < a) i else a)
  def newest(f: Text): int = f.filter(x => seen.indices().exists(i => seen[i].text.contains(x))).fold(0, (a, x) => if (firstCame(x) > a) firstCame(x) else a)
  def proven(f: Text): int = if (PROOF) newest(f) else 0
  // What you cut counts as put back in `f` only if a line of `f` is newer than every remembered cut of it. Assumed: else
  // nobody can know whether the program had seen your cut.
  def told(x: int, f: Text): bool = s.older.indices().forall(i => (s.older[i].by != "program" and s.older[i].text.contains(x) and not(seen[i + 1].text.contains(x))) implies i < newest(f))
  def far(i: int, f: Text): int = seen[i].text.exclude(f).size() + f.exclude(seen[i].text).size()
  def source(f: Text): int =
    if (not(REMEMBER) or putBack(f)) last
    else if (CARRIED and s.carried) (if (s.made == s.base) last else last - 1)
    else seen.indices().filter(i => i >= proven(f)).fold(-1, (best, i) =>
      if (best < 0) i else if (far(i, f) < far(best, f) or far(i, f) == far(best, f) and i > best) i else best)
  // Every change of yours after that text is made again in the file's text, once.
  def again(f: Text): Text = {
    val i = source(f)
    if (not(REMAKE)) join(seen[i].text, s.made, f)
    else range(i, last).foldl(f, (r, k) =>
      if (s.older[k].by == "you" or s.older[k].by == "again" and k == i) join(s.older[k].text, seen[k + 1].text, r) else r)
  }

  def fresh(t: Text): State = { there: true, file: t, carried: false, rest: [], reader: [], up: true, buf: t, ver: 0, base: t,
    made: t, older: [], record: [], kept: Set(), notice: false, win: windows(t, 0), names: named(t, 0),
    fresh: 6, typed: Set(), must: Set(), wrote: t, cuts: Set(), removed: Set(), vanished: Set(), late: [], reloads: 0 }
  def windows(t: Text, v: int): int -> Window = WINDOWS.mapBy(_ =>
    { open: true, text: t, on: { ver: v, text: t }, busy: false, composing: false, out: [], mail: [], hold: [] })
  def named(t: Text, v: int): int -> { on: Named, way: List[Named] } = WINDOWS.mapBy(_ => { on: { ver: v, text: t }, way: [] })
  action init = s' = fresh(Set(1, 2))
  // In "1 2 4" you replaced "1 2" by "3", saved; a program that had read "1 2 4" has written the first part of "1 4 5".
  action halfWay = s' = { ...fresh(Set(3, 4)), file: Set(4, 5), rest: [Set(1, 4, 5)], older: [{ text: Set(1, 2, 4), by: "you" }],
    typed: Set(3), must: Set(3), wrote: Set(4, 5), cuts: Set(1, 2) }

  // You typed "3" and it is saved; a program that had read the page before that is about to write.
  action staleReader = s' = { ...fresh(Set(1, 2, 3)), older: [{ text: Set(1, 2), by: "you" }], reader: [Set(1, 2)], typed: Set(3), must: Set(3), wrote: Set(1, 2) }

  // ---- a window
  action type_(w: int): bool = all { s.up, s.win.get(w).open, s.fresh < MAX, val a = s.win.get(w)  s' = { ...s,
    win: s.win.set(w, { ...a, text: a.text.union(Set(s.fresh)) }), typed: s.typed.union(Set(s.fresh)), must: s.must.union(Set(s.fresh)), fresh: s.fresh + 1 } }
  action cut(w: int): bool = all { s.up, s.win.get(w).open, s.win.get(w).text != Set(), nondet x = s.win.get(w).text.oneOf()  val a = s.win.get(w)  s' = { ...s,
    win: s.win.set(w, { ...a, text: a.text.exclude(Set(x)) }), typed: s.typed.exclude(Set(x)), must: s.must.exclude(Set(x)),
    wrote: s.wrote.exclude(Set(x)), cuts: s.cuts.union(Set(x)) } }
  action compose(w: int): bool = all { s.up, s.win.get(w).open, val a = s.win.get(w)  s' = { ...s, win: s.win.set(w, { ...a, composing: not(a.composing) }) } }
  action send(w: int): bool = all { s.up, val a = s.win.get(w)  all { not(a.busy), a.text != a.on.text,
    s' = { ...s, win: s.win.set(w, { ...a, busy: true, out: [{ ver: a.on.ver, text: a.text }], hold: [] }) } } }
  // A text for the window arrives. It shows it only while it has nothing of its own; then, and only then, it takes its version.
  action receive(w: int): bool = all { s.up, s.win.get(w).mail != [],
    val m = s.win.get(w).mail.head()
    val answered = m.took >= 0
    val b = { ...s.win.get(w), mail: s.win.get(w).mail.tail() }
    val a = if (answered) { ...b, busy: false, on: { ver: m.took, text: b.out.head().text }, out: [] } else b
    val clean = a.text == a.on.text and not(a.busy) and not(a.composing)
    s' = { ...s, win: s.win.set(w,
      if (clean) { ...a, text: m.page.text, on: m.page, hold: [] }
      else if (answered and WINDOW == "client") { ...a, on: { ver: m.page.ver, text: a.on.text } }
      else { ...a, hold: [m.page] }) } }
  // What was held back, when the word is composed.
  action release(w: int): bool = all { s.up, val a = s.win.get(w)  all { a.hold != [], a.text == a.on.text, not(a.busy), not(a.composing),
    s' = { ...s, win: s.win.set(w, { ...a, text: a.hold.head().text, on: a.hold.head(), hold: [] }) } } }

  // It closes with nothing on its way; the page goes on in the host, and waits there. It opens on what the host has.
  action close(w: int): bool = all { s.up, val a = s.win.get(w)  all { a.open, a.text == a.on.text, not(a.busy), a.out == [], a.mail == [], not(a.composing),
    s' = { ...s, win: s.win.set(w, { ...a, open: false, hold: [] }), names: s.names.set(w, { ...s.names.get(w), way: [] }) } } }
  action open(w: int): bool = all { s.up, not(s.win.get(w).open), val on = { ver: s.ver, text: s.buf }
    s' = { ...s, win: s.win.set(w, { open: true, text: s.buf, on: on, busy: false, composing: false, out: [], mail: [], hold: [] }),
      names: s.names.set(w, { on: on, way: [] }) } }

  // The window is loaded anew with a send on its way: that still arrives, and its answer finds nobody.
  // Assumed: what was typed and not sent is gone, as on development.
  action reload(w: int): bool = all { s.up, s.win.get(w).open, s.reloads < 3, val a = s.win.get(w)  val on = { ver: s.ver, text: s.buf }
    val sent = if (a.out != [] and a.mail.select(m => m.took >= 0) == []) a.out else []
    val unsent = a.text.exclude(a.on.text).exclude(sent.foldl(Set(), (x, o) => x.union(o.text))).exclude(s.buf).exclude(s.file)
    s' = { ...s, win: s.win.set(w, { open: true, text: s.buf, on: on, busy: false, composing: false, out: [], mail: [], hold: [] }),
      names: s.names.set(w, { on: on, way: [] }), late: s.late.concat(sent), reloads: s.reloads + 1, typed: s.typed.exclude(unsent), must: s.must.exclude(unsent) } }
  // The host knows no text that this version names any more: as a page begun in two places. So a line that you or a
  // program removed since can be back.
  action applyLate: bool = all { s.up, s.late != [], val sent = s.late.head()
    val old = sent.text.intersect(s.buf)
    val whole = s.rest.foldl(Set(), (_, x) => x)
    val r = join(old, sent.text, s.buf)
    s' = { ...s, buf: r, ver: s.ver + 2, late: s.late.tail(), removed: s.removed.exclude(r),
      cuts: s.cuts.filter(x => not(r.contains(x)) or onItsWay(x)),
      vanished: if (not(still) and s.there and s.base == s.file) s.vanished.union(sent.text.intersect(whole).exclude(r).exclude(s.cuts)) else s.vanished } }

  // ---- the host and its windows
  // The text a window says it typed on; none: the page was begun in two places, all of both stands.
  def typedOn(w: int, v: int, t: Text): Text = {
    val n = s.names.get(w).way.append(s.names.get(w).on).select(n => n.ver == v)
    if (n == []) t.intersect(s.buf) else n.head().text }
  // The sent text gets a version of its own; the joined one, if it is another, the next.
  // While the page shows half a text, one typed on an older version is not joined with it. The half is forgotten: your
  // page is the text you sent, made on the text it was typed on. The join comes when the file stands still (`take`).
  // The answer brings no other page; the draft holds your text and names that older one.
  action apply(w: int): bool = all { s.up, s.win.get(w).out != [], s.win.get(w).mail.select(m => m.took >= 0) == [],
    val a = s.win.get(w)
    val sent = { ver: s.ver + 1, text: a.out.head().text }
    val old = typedOn(w, a.out.head().ver, sent.text)
    val shown = s.names.get(w).way.append(s.names.get(w).on).select(n => n.ver == a.out.head().ver)
    val half = not(still) and s.there and s.base == s.file and s.buf == s.base and s.older != [] and shown != [] and old != s.buf
    val back = half and SIDE == "whole"
    val r = if (back) sent.text else join(old, sent.text, s.buf)
    val page = if (r == sent.text) sent else { ver: s.ver + 2, text: r }
    val whole = s.rest.foldl(Set(), (_, x) => x)
    s' = { ...s, buf: r, ver: page.ver, win: s.win.set(w, { ...a, mail: a.mail.append({ took: sent.ver, page: page }) }),
      base: if (back) old else s.base, made: if (back) old else s.made, older: if (back) s.older.slice(0, s.older.length() - 1) else s.older,
      vanished: if (not(still) and s.there and s.base == s.file) s.vanished.union(sent.text.intersect(whole).exclude(r).exclude(s.cuts)) else s.vanished,
      names: s.names.set(w, { on: sent, way: if (page == sent) [] else [page] }) } }
  // One text at a time is on its way to a window.
  action push(w: int): bool = all { s.up, s.win.get(w).open, s.names.get(w).way == [], s.names.get(w).on.ver != s.ver,
    val a = s.win.get(w)  val page = { ver: s.ver, text: s.buf }
    s' = { ...s, win: s.win.set(w, { ...a, mail: a.mail.append({ took: -1, page: page }) }), names: s.names.set(w, { ...s.names.get(w), way: [page] }) } }
  // The window says which version it shows.
  action shown(w: int): bool = all { s.up, s.names.get(w).way != [], s.names.get(w).way.head().ver == s.win.get(w).on.ver,
    s' = { ...s, names: s.names.set(w, { on: s.names.get(w).way.head(), way: [] }) } }

  // ---- the host and the file
  action take = all { s.up, s.there, s.file != s.base,
    val a = again(s.file)
    val r = join(s.made, s.buf, a)
    val leave = s.typed.intersect(s.buf).exclude(r)
    val asOld = s.older.append({ text: s.made, by: "program" })
    all {
      // Half a text must not be remembered as one that a program can have read.
      still or TAKE == "any" or not(yours),
      s' = { ...s, buf: r, base: s.file, made: a, ver: if (r == s.buf) s.ver else s.ver + 1, carried: false,
        older: if (a == s.file) asOld else asOld.append({ text: s.file, by: "again" }),
        // Typed words leave: the page as it stood is kept. Without a word, unless an older text was put back.
        kept: if (leave == Set()) s.kept else s.kept.union(s.buf), notice: s.notice or leave != Set() and putBack(s.file),
        vanished: if (still or not(dirty)) s.vanished else s.vanished.union(s.buf.intersect(s.rest.head()).exclude(r)),
        must: if (putBack(s.file)) s.must.exclude(leave) else s.must } } }
  action write = all { s.up, dirty, s.record != [{ text: s.buf, base: s.base }], s' = { ...s, record: [{ text: s.buf, base: s.base }] } }
  // Comparison and rename are one step, as on development. A program still writing goes on into a file nobody sees.
  val canSave = s.up and dirty and s.there and s.file == s.base and (still or not(WAIT))
  action save = all { canSave, s' = { ...s, file: s.buf, base: s.buf, made: s.buf, rest: [], record: [],
    older: if (s.buf == s.made) s.older else s.older.append({ text: s.made, by: "you" }) } }
  // The text in the file does not go by time.
  action tenMinutes = all { s.up, s.older != [], s.reader == [], still, s.file == s.base, s.made == s.base, s' = { ...s, older: [] } }
  // The file is gone. Something of yours waits: it goes to "Unsaved work".
  action lost = all { s.up, not(s.there), s' = { ...s, kept: if (dirty) s.kept.union(s.buf) else s.kept, buf: Set(), ver: s.ver + 1, base: Set(),
    made: Set(), older: [], record: [], there: true, file: Set(), carried: false, wrote: Set(), must: s.must.exclude(s.buf).exclude(s.made),
    typed: if (dirty) s.typed else s.typed.exclude(s.buf) } }

  // ---- programs
  action read = all { s.reader == [], still, s.there, s' = { ...s, reader: [s.file] } }
  // What was in the file or on the page and is not in `f`, which was made of a text Tine does not know.
  def unseen(f: Text): Text = s.file.union(s.base).union(s.made).exclude(f)
  // It adds a line and removes at most one it had read; the first part of the write may stand alone for a while.
  // Assumed: a program with an old copy does not remove what you removed too, also if another one put it back since; no
  // rule can tell that from a new copy.
  action overwrite = all { s.reader != [], still, s.there, s.fresh < MAX,
    val copy = s.reader.head()
    nondet gone = Set(Set()).union(copy.intersect(s.made).exclude(s.cuts).map(x => Set(x))).oneOf()
    nondet late = Set(Set(), copy).union(copy.map(x => Set(x))).oneOf()
    val final = copy.exclude(gone).union(Set(s.fresh))
    // Assumed: Tine runs, has looked at the text the program read, and still remembers it.
    val known = s.up and seen.indices().exists(i => seen[i].text == copy)
    s' = { ...s, file: final.exclude(late), carried: false, rest: if (late.intersect(final) == Set()) [] else [final], reader: [], fresh: s.fresh + 1,
      must: s.must.exclude(if (known) gone else unseen(final)), typed: if (known) s.typed else s.typed.exclude(unseen(final)),
      // What it did not know of another program's is overwritten by it, not by Tine.
      wrote: s.wrote.intersect(final).union(Set(s.fresh)).filter(x => told(x, final)), removed: Set() } }
  action finish = all { not(still), s.there, s' = { ...s, file: s.rest.head(), rest: [] } }
  // Syncthing brings a text that was made from the one in the file; it looks before it renames.
  action deliver = all { still, s.there, s.fresh < MAX,
    nondet gone = Set(Set()).union(s.file.map(x => Set(x))).oneOf()
    val final = s.file.exclude(gone).union(Set(s.fresh))
    val known = s.up and (s.file == s.base or s.carried)
    s' = { ...s, file: final, carried: known, fresh: s.fresh + 1, wrote: s.wrote.exclude(gone).union(Set(s.fresh)).filter(x => told(x, final)),
      must: s.must.exclude(if (known) gone else unseen(final)), typed: if (known) s.typed else s.typed.exclude(unseen(final)),
      removed: if (known) s.removed.union(gone) else Set() } }
  // Your own deletion that is not saved yet, in the host or in a window, is no answer to what the program puts back.
  def onItsWay(x: int): bool = s.made.contains(x) and not(s.buf.contains(x)) or WINDOWS.exists(w => { val a = s.win.get(w)
    val sent = a.out.foldl(a.on.text, (_, o) => o.text)
    (a.on.text.contains(x) or sent.contains(x)) and not(a.text.contains(x)) or a.on.text.contains(x) and not(sent.contains(x)) })
  // Somebody puts back an earlier text and means it, exactly or with a line more.
  action restore = all { s.up, s.older != [], still, s.there, s.file == s.base, s.fresh < MAX,
    nondet i = s.older.indices().oneOf()
    nondet more = Set(Set(), Set(s.fresh)).oneOf()
    all { s.older[i].text != s.base, s' = { ...s, file: s.older[i].text.union(more), carried: false, fresh: s.fresh + 1,
      wrote: (if (more == Set()) s.older[i].text.filter(x => not(onItsWay(x))) else s.older[i].text.exclude(s.cuts)).union(more), removed: Set() } } }
  // A program reads the page and puts back what an earlier text had, with a line more. All of it counts, what you cut too.
  action putsBack = all { s.up, s.older != [], still, s.there, s.file == s.base, s.made == s.base, s.fresh < MAX,
    nondet i = s.older.indices().oneOf()
    val back = s.older[i].text.exclude(s.file)
    val final = s.file.union(back).union(Set(s.fresh))
    all { back != Set(), s' = { ...s, file: final, carried: false, fresh: s.fresh + 1,
      wrote: s.wrote.union(back.filter(x => not(onItsWay(x)))).union(Set(s.fresh)).filter(x => told(x, final)), removed: Set() } } }
  // Who deletes the file means what was in it. While Tine runs, `lost` keeps what was not saved.
  action remove = all { s.there, still, s' = { ...s, there: false, file: Set(), carried: false, wrote: Set(), reader: [],
    typed: if (s.up) s.typed else s.typed.exclude(s.file), must: s.must.exclude(s.file) } }

  // ---- a kill, and the fresh start
  def recorded: Text = s.record.foldl(Set(), (a, r) => a.union(r.text))
  action kill = all { s.up,
    // Accepted: at most the last half second, what no record or file has yet; and your last saves, when the file has
    // been overwritten and Tine has not looked yet.
    val left = s.rest.foldl(s.file, (a, r) => a.union(r)).union(recorded)
    s' = { ...s, up: false, older: [], carried: false, typed: s.typed.intersect(left.union(s.kept)), must: s.must.intersect(left), removed: Set() } }
  action start = all { not(s.up), still or not(WAIT),
    // Nobody touched the file since: the record's text goes on. Otherwise it waits in "Unsaved work".
    val go = s.record != [] and s.there and s.file == s.record.head().base
    val t = if (go) recorded else s.file
    // Assumed: where a program put back exactly the text the record was made on, your cut in the record goes before it.
    s' = { ...s, up: true, there: true, buf: t, ver: s.ver + 1, base: s.file, made: s.file, older: [], record: if (go) s.record else [],
      wrote: if (go) s.wrote.exclude(s.cuts.exclude(t)) else s.wrote,
      kept: if (s.record != [] and not(go) and s.file != recorded) s.kept.union(recorded) else s.kept,
      must: s.must.intersect(t), win: windows(t, s.ver + 1), names: named(t, s.ver + 1) } }

  action host = any { take, write, save, lost, start, save }
  action window = { nondet w = WINDOWS.oneOf()  any { type_(w), type_(w), cut(w), compose(w), release(w), send(w), send(w), receive(w), receive(w), any { close(w), open(w) } } }
  action wire = { nondet w = WINDOWS.oneOf()  any { apply(w), push(w), shown(w), any { reload(w), applyLate } } }
  action programs = any { read, overwrite, finish, deliver }
  action rare = any { restore, putsBack, tenMinutes, any { kill, remove } }
  action step = any { host, window, window, wire, wire, any { programs, programs, rare } }

  // ---- what must hold
  // What a window will say with its next text is true: the version names the very text it had, and the host still has it.
  val named_ = s.up implies WINDOWS.forall(w => not(s.win.get(w).open) or s.win.get(w).busy or s.names.get(w).way.append(s.names.get(w).on).select(n => n == s.win.get(w).on) != [])
  // Nothing typed is gone, unless you removed it or it left before Tine could see it.
  val everywhere = WINDOWS.map(w => s.win.get(w).text.union(s.win.get(w).out.foldl(Set(), (a, o) => a.union(o.text)))).flatten()
    .union(s.late.foldl(Set(), (a, o) => a.union(o.text))).union(s.buf).union(s.file).union(s.rest.foldl(Set(), (a, r) => a.union(r))).union(recorded).union(s.kept)
  val nothingTypedIsGone = s.typed.subseteq(everywhere)
  // Once Tine has the file as it stands, the page (with what windows still have to send) has what you typed, unless a
  // program that had read it removed it; what programs wrote; and nothing that a carried text removed.
  val taken = s.up and s.there and still and s.file == s.base
  val coming = WINDOWS.map(w => s.win.get(w).text.union(s.win.get(w).out.foldl(Set(), (a, o) => a.union(o.text))).exclude(s.win.get(w).on.text)).flatten().union(s.late.foldl(Set(), (a, o) => a.union(o.text)))
  val typedIsThere = taken implies s.must.subseteq(s.buf.union(coming))
  val wroteIsThere = taken implies s.wrote.subseteq(s.buf)
  val removedIsGone = taken implies s.removed.intersect(s.buf) == Set()
  // When nothing is on its way and nothing is held, the windows show the page.
  val shownIsPage = s.up and WINDOWS.forall(w => { val a = s.win.get(w)  and { a.out == [], a.mail == [], a.hold == [], a.open, s.names.get(w).way == [], s.names.get(w).on.ver == s.ver } })
    implies WINDOWS.forall(w => s.win.get(w).text.exclude(s.win.get(w).on.text).subseteq(s.typed) and s.win.get(w).on.text == s.buf)
  // The page never waits for an answer: with something unsaved and a file that stands still, a step of the host is there.
  val neverWaits = (s.up and dirty and still and s.there and s.file == s.base) implies canSave
  // Half a text takes nothing off your page.
  val halfIsNoSide = s.vanished == Set()
  val safe = halfIsNoSide and named_ and nothingTypedIsGone and typedIsThere and wroteIsThere and removedIsGone and shownIsPage and neverWaits
  // Reached, so that `safe` says something (each must be found violated).
  val notQuietAfterMuch = not(taken and not(dirty) and s.fresh > 11 and s.older.length() > 2)
  val neverRemade = not(s.up and s.there and s.file != s.base and s.older.indices().exists(i => s.older[i].by == "you" and source(s.file) <= i))
  val neverToldBack = not(s.up and s.there and s.file != s.base and s.cuts.intersect(s.wrote).intersect(s.file).exclude(s.made) != Set())
  val neverAtOnce = not(not(still) and s.file == s.base)
  val neverHalfSent = not(s.up and not(still) and s.base != s.file and dirty and s.older == [] and s.win.get(0).busy)
  val neverClosedWaiting = not(s.up and dirty and s.file != s.base and WINDOWS.forall(w => not(s.win.get(w).open)))
  val neverTypedOn = not(s.up and WINDOWS.exists(w => s.win.get(w).busy and s.win.get(w).mail != [] and s.win.get(w).out.head().text != s.win.get(w).text
    and s.win.get(w).mail.head().page.text != s.win.get(w).out.head().text))

  // The first part alone would take "3" off the page: it waits, and the whole text tells what the program had read.
  // You deleted "1 2" and typed "3"; an agent puts "1 2" back with the note "6".
  action sectionBack = s' = { ...fresh(Set(3, 4)), file: Set(1, 2, 3, 4, 6), fresh: 7, older: [{ text: Set(1, 2, 4), by: "you" }, { text: Set(4), by: "you" }],
    typed: Set(3), must: Set(3), wrote: Set(1, 2, 3, 4, 6), cuts: Set(1, 2) }
  // You cut "6" and it is recorded; a program removes it too; the text before is put back exactly, Tine is killed before it looks.
  action putBackSix = s' = { ...fresh(Set(1, 2)), file: Set(1, 2, 6), base: Set(1, 2), older: [{ text: Set(1, 2, 6), by: "program" }],
    record: [{ text: Set(1, 2), base: Set(1, 2, 6) }], wrote: Set(1, 2, 6), cuts: Set(6), fresh: 7 }
  run recordTest = putBackSix.then(kill).then(start).expect(wroteIsThere)
  run sectionTest = sectionBack.then(take).expect(s.buf == Set(1, 2, 3, 4, 6))
  run halfTest = halfWay.then(take.fail()).then(halfWay).then(finish).then(take).expect(s.buf == Set(3, 4, 5))
  // "1 2" is open; a program writes "1 2 6" and stops after "1". The window shows no half yet, types "7" on "1 2".
  action halfShown = s' = { ...fresh(Set(1, 2)), file: Set(1), rest: [Set(1, 2, 6)], fresh: 7, wrote: Set(1, 2, 6) }
  run halfSentTest = halfShown.then(take).then(type_(0)).then(send(0)).then(apply(0)).expect(s.buf == Set(1, 2, 7) and s.base == Set(1, 2))
    .then(receive(0)).expect(s.win.get(0).text == Set(1, 2, 7)).then(finish).then(take).expect(s.buf == Set(1, 2, 6, 7))
  // You type, a program adds a line, you type on before the answer is there, and send again.
  run typedOnTest = init.then(all { s.fresh == 6, type_(0) }).then(send(0)).then(read).then(overwriteWith(Set())).then(take).then(apply(0)).then(type_(0))
    .then(receive(0)).then(send(0)).then(apply(0)).expect(Set(6, 7, 8).subseteq(s.buf))
  action overwriteWith(gone: Text): bool = all { s.reader != [], s' = { ...s, file: s.reader.head().exclude(gone).union(Set(s.fresh)), reader: [],
    fresh: s.fresh + 1, wrote: s.wrote.union(Set(s.fresh)) } }
}

module real { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
// Each part of the rule taken out: `safe` must fail.
module takesHalf { import plain_join(WINDOW = "own", SIDE = "any", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module oldWindow { import plain_join(WINDOW = "client", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module takesAny { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "any", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module noWait { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = false, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module forgets { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = false, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module remakesAll { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = false, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module guessesAll { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = false, PROOF = true, MAX = 20, WINDOWS = Set(0)).* }
module noProof { import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = false, MAX = 20, WINDOWS = Set(0)).* }
// The condition that a host has one window: with two, lines that the program has not written yet leave the page for a while
// (`safe` fails); when it has finished, all are back.
module twoWindows {
  import plain_join(WINDOW = "own", SIDE = "whole", TAKE = "none", WAIT = true, REMEMBER = true, REMAKE = true, CARRIED = true, PROOF = true, MAX = 20, WINDOWS = Set(0, 1)).*
  run twoWindowsTest = halfShown.then(take).then(push(1)).then(receive(1)).then(shown(1)).then(type_(1)).then(send(1)).then(apply(1))
    .then(type_(0)).then(send(0)).then(apply(0)).expect(s.vanished != Set()).then(finish).then(take).expect(Set(1, 2, 6, 7, 8).subseteq(s.buf))
}

// 2026-12-26, both changes are kept (s3.6): the base is the file's text as Tine knows it from the moment a rename
// succeeds, not only once the save is confirmed, so what is typed after an unconfirmed save is never compared with an
// older text. And a text typed on an older version comes with that older text (g.texts), which is its base: UNKNOWN
// is left for what a start finds. `conflict` says here that the file holds a text the page is not made from. The host
// joins the two when the save is due and asks only where both changed one place; to this model texts are opaque, so
// it always asks. What is joined, and when, is in outside.qnt.
// 2026-12-25, one rule for a cut-off rename or merge (s3.5, s3.6 and s3.7 alike). `launch` asks each such operation
// one question before anything else reads or writes a page, and writes no page itself. Every new page's file must hold
// its text or the place be as it was: then the operation is running again, in the order of s3.2 below, with the same
// record, the same guarded saves and the same new tries after a failed one. Otherwise it is over: old pages and links
// stand; a new page's text is dropped only if its old page's file holds the same text. launchUnread: a place that
// cannot be read counts as it was. A page belongs to one operation's record (absorb), so no older record outlives it.
// While the program runs, the old page's removal checks the new page's file in its last step, and giving up a new
// page not written yet gives up the whole rename (that replaces the cancellation of s3.2 below). A text typed under
// the old name is saved like any other. A recovered text without a file waits for the user.
// Removed with it: the pair phases and decisions (rewrite, restore, resave after a relaunch) and their mutants, and
// MRH, whose held-source guard went with the cancellation. New mutants: MSettle*, MNewPageSaves, MGiveUpOne, MGiveUpGone, MGiveUpTyped, MKeepsNew, MStartSkips, MTypedWaits, MTypedNoLook, MGivenUpOwes, MMade*,
// MFailEnds, MNotBusy, MTwoRecords.
// Every operation has a record, and a page it makes is asked the same question by itself: written where its place is
// free, else unsaved text. Only a text nobody but the user made waits for having no file.
// og storage, model s3.6 (2026-10-27): s3.5 + ordinary creating-save slot admission (JA5).
// flush refuses when base is ABSENT and another path claims the logical name; input/drafts stay intact.
// Physical pre-publication attempts are not model admissions; retained input has separate draft witnesses.
// A claimant arriving after flush remains a production check obligation, not global uniqueness.
// MNC bypasses only this new guard; an independent bad tag records admission before publication.
// Progress is a scheduling assumption, not a safety theorem. The directed-scenario/replay supplement
// checks bounded default-policy witnesses, including draftSync; MPD starves that witness deliberately.
// Conservativity vs s3.5: only claimed creating flushes are removed. All other transitions are identical.
// The s3.5 Lean proof and transcription retain their own hashes and are not an s3.6 proof.
// og storage, model s3.5 (2026-10-14): s3.4 + held-source guard on cancelling Discard (superseded, see above).
// Abstraction: claimed contains pages whose name is owned by another, non-exempt path (an .md/.org twin,
// another spelling, or an unreadable owner). One occupancy bit per page suffices: claimant bytes, spelling,
// readability and multiplicity do not change this refusal. extClaim delivers/removes a durable claimant;
// it never changes the primary path, held bytes or expected base, and survives down/power/launch.
// Guarantee NS (admission safety): no opApply admits a Write planned over ABSENT while another path claims
// that page's name. Such an admission would draft/acknowledge a creation over an occupied slot, producing
// two files for one name on publication. A refusal is disabled (Changed/stutter), before drafts or versions.
// This is not global uniqueness: external deliveries after admission may collide, and old writers are
// unchanged. Claims omit the transaction move's exempt source. Post-admission slot checks, locks, name
// resolution and preflight parsing remain implementation obligations; this extension checks only C3.
// NS is recorded independently of publication in g.bad as name-slot-create-over-claim, so the existing
// transitions/guarantee catches admission itself, even if later publication refuses. MNS skips only C3.
// Conservativity: initially claimed is empty; every old action preserves it; without extClaim the new guard
// is true and the new bad tag cannot arise. Project away claimed to recover every old transition exactly.
// New: Sys.claimed, extClaim, opApply guard/bad tag, MNS. No old action/check/scenario/mutant is removed.
// --- s3.3 header follows.
// og storage, model s3.3 (2026-10-11): s3.2 + opApply, one host operation (HostOp; Martin 2026-10-11: the page host
// is the only page writer, specs/campaigns/2026-10-host-only-writer/DESIGN.md). Every feature that changes pages
// does it through opApply: per page an effect (a new text, or a deletion) computed from the bytes it expected, and
// an optional move (dst receives src's text; src is deleted last) that installs opRename's order. Admission is
// opRename's plus the expected bytes (a stale plan is refused). opRename and opDelete are unchanged; a rename
// with no rewritten reference and a delete are also opApply instances (scenarios ownApplyRename, ownApplyDelete).
// New: action opApply; tag op-stale-base; mutants MEX, MAC, MAN, MAM. Previous: og/merged/storage-s3.qnt (s3.2).
// --- s3.2 header follows.
// og storage, model s3.2 (2026-10-10): s3.1 + a rename's in-run write order (Martin 2026-10-10 evening, option 2:
// STEP3-DESIGN "rename ordering = option 2, the in-run guarantee only"). While the backend runs, a full rename
// publishes its destination, then its rewritten referrers, then its source's deletion: in-memory gates (state
// gates, set by opRename, cleared by down; launch starts with none). A page's witness is its own save's Published
// at the operation's version or later (dirSync(ok)); a gated page's save does not start. A Discard of the
// unwitnessed destination cancels the order: the source, if it still holds the operation's deletion, takes its
// disk bytes. D4 with no chaining: an operation over a page of a running order waits until that order ends.
// Across a crash, power cut or graph switch only no-loss and completion at relaunch hold (SPEC-s3 accepted
// effects). Checked by two invariants beside the unchanged guarantee: orderHolds (ghost obligations recorded at
// opRename, independent of the gates, retired only by publication or that cancellation, checked at every save
// start, cleared by down) and renameResolves (a renamed page's source or destination file exists; cleared by down,
// so checked between power cuts only). Mutants MDF, MRD, MPR, MCV, MRF break the gates; each fails orderHolds
// with no power cut. Previous: og/merged/storage-s3.qnt (s3.1, SHA-256 614f82a8...).
// --- s3.1 header follows.
// og storage, model s3.1 (2026-10-09): s3 + `load`; an operation reads only pages the backend holds.
// s3.1 (step-2 implementation, lane 2a milestone 3): s3's operation read an unheld page from disk inside the
// same atomic step that wrote its drafts. The implementation cannot do that against another program: it reads
// the paths, then installs the drafts durably, and another program may write a path in between (two concrete
// counterexamples: specs/campaigns/2026-10-storage-s3-impl/LANE-2a-M3-BLOCKER.md and A1-CHECK.md). So the
// backend now loads each unheld page an operation changes as its own step (`load`: one path read, the page
// becomes held and clean, as an open without a window), and opRename/opDelete require every page they change
// to be held. The operations' transitions on held pages are unchanged. Previous: snapshots/
// storage-s3.2026-10-09-pre-s3.1.qnt.
// --- s3 header follows.
// og storage, model s3 (2026-10-09): s2 + page rename (with reference rewrite) and page delete.
// s3 is a conservative extension of s2.1 = s2 + the observe fix below (Martin 2026-10-09: "behaves exactly the same outside those added
// operations"). Changes to s2's text, each the identity on runs without the new operations:
// - PAGES may hold more than two paths; paths 0 and 1 start as in s2, any further path starts absent.
//   power, wOp and launch's version numbering are written for any number of paths (same transitions on two).
// - rename (the save's file step) moves the bytes it removes to the trash, and records them in g.removed, when
//   the save writes "no file"; dirSync makes the trash durable with the path; power reverts it with the path.
//   G also accepts bytes a page operation computed its text from (g.opRead). A save writes "no file" and
//   g.opRead is non-empty only after a new operation.
// New: state trash, trashStable; ghost opRead, removed, delDurable; actions opRename, opDelete, flushDel;
// tags D4-unclean-page-changed, rename-clobbered-target; guarantee conjunct trashed. Prose: SPEC-s3.md.
// Decisions D4-D6 (Martin 2026-10-09, defaults accepted): a page an operation would change must be clean
// (the client saves first; until then the operation is refused); no intent record (every page the operation
// changes is drafted, in one file, so launch completes an interrupted operation); delete moves the file to
// the graph trash.
//
// --- s2 header follows.
// og storage, simple model s2 (2026-10-07). Candidate to replace storage.qnt (round 2, storage-r2.qnt).
// s1 + the Sol/high review (subagent-tasks/notes/s1-review.md) + the epoch quotient from the reduction lane.
//
// Design (Martin 2026-10-07, OS1/OS2):
// - The backend owns every page's state and does all file I/O. One page is never touched by two backend
//   steps at once: a save holds the page from start to answer, and the window's requests wait for it.
// - The window is an editor client. It sends its text with the backend version it was typed on, and shows
//   what the backend pushes. A text typed on a version the backend has moved past (a change loaded while
//   the user typed) becomes a conflict with an unknown base: never saved until the user resolves it.
// - A multi-file operation (here: a move of text from one page to another) is ordinary edits of its pages,
//   with no operation record. Applying it first writes the receiving page's new text to the draft store; if
//   that write fails the move is refused. So the moved text is durable before anything else happens, and an
//   interrupted move leaves a duplicate, never a loss, on a filesystem that keeps an fsynced rename. On a
//   weak filesystem (R3) a power cut may revert the receiver's acknowledged save after its draft is gone,
//   and the moved text is lost with it, like any acknowledged save there. An interrupted operation is not
//   completed or undone (accepted by Martin 2026-10-07, as in original Logseq).
// - Implementation obligations the model assumes (checked by conformance tests, not here):
//   a page's reads and the application of their result are serialized, and an older read never applies
//   after a newer one; draft writes and removals for a page are serialized, carry the version they write, and
//   one older than what the store holds is never applied; a move holds both pages from its draft write to
//   their update; the backend takes a window request (it is in the request queue) before the window counts
//   it as sent; every answer carries its request's identity and window generation, and an answer for an
//   earlier window or another request is dropped; an orderly switch drains the window, the backend and every
//   in-flight draft write before it closes.
//
// Texts are small integers; equal integers are equal bytes.
module storage {
  // ================================================================ parameters
  pure val PAGES = Set(0, 1, 2)
  pure val TEXTS = Set(1, 2, 3)
  pure val ABSENT = -1          // no file at the path
  pure val NONE = -2            // no draft / no value
  pure val UNKNOWN = -3         // base of a text typed on a version the backend has moved past
  // Environment capabilities (accepted races and faults). The driver rewrites this line per profile.
  pure val RACES: Set[str] = Set("crash", "power")
  // Deliberately broken variants, to show the properties catch losses. "none" is the spec.
  pure val MUTANT: str = "none"
  // SWEEP-MUTS: {'MRN1': 'base', 'MRN2': 'base', 'MRN3': 'base', 'MRN4': 'base', 'MRN5': 'base', 'MTS': 'base', 'MDT': 'base', 'MC': 'base', 'MC1': 'R1', 'MQ': 'base', 'MLS': 'base', 'MLO': 'base', 'MCL': 'base', 'MX': 'base', 'MST': 'base', 'MWA': 'base', 'MOD': 'base', 'MIS': 'base', 'MDQ': 'base', 'MRB': 'base', 'MUnconfirmedOver': 'base', 'MLR': 'base', 'MRO': 'base', 'MRE': 'base', 'MAK': 'base', 'MDO': 'base', 'MBD': 'base', 'MDA': 'base', 'MDE': 'base', 'MDD': 'base', 'MDF': 'base', 'MRD': 'base', 'MPR': 'base', 'MCV': 'base', 'MRF': 'base', 'MEX': 'base', 'MAC': 'base', 'MAN': 'base', 'MAM': 'base', 'MNS': 'base', 'MNC': 'base', 'MPD': 'base', 'MSkipPrecheck': 'base', 'MDropRetained': 'base', 'MRejectRetainedSwitch': 'base', 'MDoubleOwner': 'base', 'MOverlapMoves': 'base', 'MSettleAny': 'base', 'MSettleDrop': 'base', 'MSettleLinks': 'base', 'MSettleForgetsOld': 'base', 'MNewPageSaves': 'base', 'MGiveUpOne': 'base', 'MTypedWaits': 'base', 'MTypedNoLook': 'base', 'MGiveUpGone': 'base', 'MGiveUpTyped': 'base', 'MKeepsNew': 'base', 'MStartSkips': 'base', 'MGivenUpOwes': 'base', 'MMadeWaits': 'base', 'MMadeBlind': 'base', 'MMadeForgotten': 'base', 'MMadeOnce': 'base', 'MFailEnds': 'base', 'MNotBusy': 'base', 'MTwoRecords': 'base', 'MTypedOnOld': 'base'}
  // s3.4 additionally tests the isolated C3 mutant in the ordinary sweep.
  // SWEEP-CONTROL: {}
  // TLC bounds (tlc2.py rewrites these three lines).
  pure val VMAX: int = 1000
  pure val EMAX: int = 1000
  pure val QMAX: int = 1000

  // ================================================================ state
  type Page = {
    held: bool,                  // the backend holds a buffer for the path
    buf: int, base: int,         // buffer bytes; the disk bytes the buffer is based on (UNKNOWN: see above)
    ver: int,                    // buffer version: changes on every buffer change
    risk: bool,                  // at risk: has (or is getting) a draft
    conflict: bool,
    typed: bool,                 // the buffer holds input Tine has not itself published
    obs: int                     // the disk bytes last read
  }
  type Draft = { bytes: int, base: int, ver: int }
  type Job = { on: bool, p: int, bytes: int, base: int, ver: int, phase: int, ep: int }
  // The window's copy of a page: its text, the backend version that text was typed on, unsent input,
  // a request awaiting its answer, and the conflict shown (with the disk bytes shown).
  type W = { on: bool, text: int, bv: int, pend: bool, sent: bool, obs: int, conf: bool }
  // The backend's newest state for the window, per page (a newer push replaces an unread one).
  // ack: the version the window's request produced (-1: not an answer). held false: the page could not open.
  // took: at version ack the page's buffer is the text the window's request carried (an applied submit or move).
  type Mail = { on: bool, held: bool, ver: int, text: int, obs: int, conf: bool, ack: int, took: bool }
  // A window request, in order. op: p = src, q = dst, t/t2 their new texts, bv/bv2 their versions.
  // submit: ro != NONE resolves a conflict against the disk bytes ro that the user was shown.
  // cur: sent by the current window (a reload marks every queued request as from an earlier window, whose
  // answers are dropped; only this equality is ever observed, so no epoch counter is needed).
  type Up = { kind: str, p: int, q: int, t: int, t2: int, bv: int, bv2: int, ro: int, cur: bool }
  // s3.2: one running rename's order (in memory). vers: per page, the version the operation installed (NONE: not
  // the operation's page); open: its pages still without their witness. A referrer waits for dst; src waits for
  // every other page.
  type Gate = { moves: Set[(int, int)], vers: int -> int, open: Set[int] }
  // The one durable record of an operation: its moves (new page, old page; none for most operations) and each
  // page's text and base. It stands while one of the operation's saves is still to publish. A page belongs to
  // one record. A start asks a cut-off rename or merge one question (goes) and runs it again or drops it; a page made
  // without an old one is asked the same question by itself.
  type Op = { moves: Set[(int, int)], records: int -> Draft }
  type Sys = {
    alive: bool,
    claimed: Set[int],          // s3.4: another, non-exempt path claims this page's name
    disk: int -> int,            // what a read sees now
    stable: int -> int,          // what a power cut cannot revert
    drafts: int -> Draft,        // durable (app data, strong filesystem)
    trash: int -> Set[int],      // s3: per path, the bytes a Tine delete moved to the graph trash
    trashStable: int -> Set[int], // s3: the part of trash a power cut cannot revert (as stable for paths)
    pages: int -> Page, job: Job,
    w: int -> W, mb: int -> Mail, up: List[Up],
    gates: List[Gate],             // running renames' orders, in install order
    ops: List[Op],                 // the operations' durable records, oldest first
    carried: int -> (int, int),    // per old page whose file Tine has not taken away yet: its new page, and the text Tine last published there (NONE: none yet; in memory)
    owners: Set[int],              // 0 is this host; 1 is another claimant of the same namespace
    draftOK: bool,
    // Pages whose file was written after their newest draft was (the two files' dates tell it), and the part of
    // that a power cut leaves.
    later: Set[int], laterStable: Set[int]
  }
  var s: Sys

  // ---------------------------------------------------------------- ghost (the guarantee's bookkeeping)
  type Promise = { on: bool, bytes: int, ver: int, saved: bool, ep: int }
  type Ghost = {
    vc: int,                              // version counter (never reset)
    promise: int -> Promise,              // per page: the newest acknowledged text
    ext: int -> int,                      // per path: number of external writes so far
    wrote: int -> Set[(int, int)],        // per page: (bytes, version) Tine put at the path or in a draft
    owed: Set[(int, int)],                // (page, text) the window sent and the backend has not yet taken
    guard: bool,                          // the running save's guard check found the base on disk
    seen: int -> Set[int],                // per page, every file content the window has shown the user (G)
    mine: Set[int],                       // pages the current user request may replace (transient)
    opRead: int -> Set[int],              // s3: per page, file bytes a page operation computed its new text from
    removed: int -> Set[int],             // s3: per path, bytes a Tine delete removed from it
    delDurable: int -> Set[int],          // s3: the part of removed whose delete a directory sync made durable
    doomed: int -> int,                   // per path: the file under a page that was shown empty when text was typed on it
                                          // (NONE: none), until the user's own answer about it
    // s3.2: (page, dep, ver, dst): page's save may start only after dep published version ver (dst: its rename's
    // destination). Recorded by a full opRename, retired only by that publication or by a Discard that cancels
    // it; cleared by down. Independent of the gates.
    obl: Set[(int, int, int, int)],
    renamed: Set[(int, int)],             // s3.2: (src, dst) of a full rename whose source had a file, until down or
                                          // a later change of either
    orderOk: bool,                        // s3.2: no save started with an unretired obligation
    texts: int -> int,                    // each version's text
    bad: Set[str]                         // violated transition properties, recorded by the step
  }
  var g: Ghost

  // ================================================================ constants and helpers
  pure val NOPAGE: Page = { held: false, buf: ABSENT, base: ABSENT, ver: 0, risk: false, conflict: false,
    typed: false, obs: ABSENT }
  pure val NODRAFT: Draft = { bytes: NONE, base: NONE, ver: 0 }
  pure val NOJOB: Job = { on: false, p: 0, bytes: 0, base: 0, ver: 0, phase: 0, ep: 0 }
  pure val NOW: W = { on: false, text: ABSENT, bv: -1, pend: false, sent: false, obs: ABSENT, conf: false }
  pure val NOMAIL: Mail = { on: false, held: false, ver: 0, text: ABSENT, obs: ABSENT, conf: false, ack: -1, took: false }
  pure val NOCARRY: (int, int) = (NONE, NONE)
  pure val NOPROMISE: Promise = { on: false, bytes: NONE, ver: 0, saved: false, ep: 0 }

  pure def clean(pg: Page): bool = not(pg.typed) and pg.buf == pg.base and not(pg.risk)
  pure def dirty(pg: Page): bool = not(clean(pg))
  // The draft store mirrors the backend: a page has a draft exactly when it is at risk.
  pure def draftEntry(pg: Page): Draft = if (pg.held and pg.risk) { bytes: pg.buf, base: pg.base, ver: pg.ver } else NODRAFT

  // §2: apply a read of the path (bytes v) to a page. nv is the version a load gets.
  pure def table(pg: Page, v: int, nv: int): Page =
    val q = { ...pg, obs: v }
    // The same file again answers no question.
    if (pg.conflict and pg.obs == v and v != q.buf and pg.base != UNKNOWN) pg
    else if (MUTANT == "MQ" and v == q.buf) { ...q, base: v, conflict: false, risk: false, typed: false }
    else if (v == q.base) { ...q, conflict: false }
    else if (clean(q) or (MUTANT == "MLO" and not(q.risk))) { ...q, buf: v, base: v, ver: nv, conflict: false, typed: false }
    // Equal bytes advance the base but publish nothing: the input is still Tine's to save (an external change
    // wins only over text Tine itself published by a guarded rename).
    else if (v == q.buf) { ...q, base: v, conflict: false }
    else { ...q, conflict: true, risk: true }

  // A save's outcome. The page was held throughout, so the outcome is about the buffer as it is. The backend
  // does not read the path here; its next read (observe) reconciles.
  pure def onReply(pg: Page, out: str, bytes: int): Page =
    if (out == "Published") { ...pg, base: bytes, typed: false, risk: false }
    else if (out == "Uncertain" and MUTANT == "MLS") { ...pg, base: bytes, typed: false, risk: false }
    else { ...pg, risk: true }

  // A window submit applied to a page: on the version it was typed on, an edit (MST: on any version). A text typed
  // on an older one was made from that one's text, from: over a clean page that is its base; over a page with text
  // of its own the two are apart. MIS: the submit is answered but not applied.
  // A page shown empty while its file still waits to be removed has no file to type on: the file is not what was
  // typed on, and the user is asked (MTypedOnOld: the base stays, and the typed text replaces the file). The old
  // page of a rename (carried) keeps its base: that text stands on the new page.
  pure def submitTo(pg: Page, t: int, bv: int, v: int, from: int, carried: bool): Page =
    if (MUTANT == "MIS") pg
    else {
      val gone = not(carried) and pg.buf == ABSENT and pg.base != ABSENT and pg.base != UNKNOWN and MUTANT != "MTypedOnOld"
      val asks = pg.conflict or (gone and pg.obs != ABSENT and pg.obs != NONE)
      val p0 = if (not(gone)) pg else { ...pg, base: ABSENT, conflict: asks, risk: pg.risk or asks }
      val q = { ...p0, buf: t, typed: true, ver: v }
      if (bv == pg.ver or MUTANT == "MST" or t == pg.buf) q
      else if (clean(pg)) { ...q, base: from, obs: pg.buf, conflict: from != pg.buf, risk: from != pg.buf }
      else { ...q, conflict: true, risk: true } }

  // A promise moves only forward in version; an ended promise keeps its version as a watermark.
  pure def ack(pr: Promise, bytes: int, ver: int, saved: bool, ep: int): Promise =
    if (ver > pr.ver or (ver == pr.ver and pr.on and saved and not(pr.saved)))
      { on: true, bytes: bytes, ver: ver, saved: saved, ep: ep }
    else pr
  pure def endPromise(pr: Promise, watermark: int): Promise = { ...pr, on: false, ver: watermark }

  pure def filterOps(ops: List[Op], keep: Op => bool): List[Op] =
    ops.foldl(List(), (acc, op) => if (keep(op)) acc.append(op) else acc)

  def down(sys: Sys): Sys =
    { ...sys, alive: false, pages: PAGES.mapBy(_ => NOPAGE), job: NOJOB,
      w: PAGES.mapBy(_ => NOW), mb: PAGES.mapBy(_ => NOMAIL), up: List(), gates: List(), owners: sys.owners.exclude(Set(0)),
      carried: PAGES.mapBy(_ => NOCARRY) }
  def gDown(gh: Ghost): Ghost = { ...gh, owed: Set(), guard: false, obl: Set(), renamed: Set() }
  def locked(p: int): bool = s.job.on and s.job.p == p
  // The answer to a window request goes to the window that sent it; an earlier window's answer is dropped.
  pure def ackMail(sys: Sys, p: int, ok: bool, v: int, took: bool): Sys =
    if (not(ok)) sys
    else { val pg = sys.pages.get(p)
      { ...sys, mb: sys.mb.set(p, { on: true, held: pg.held, ver: pg.ver, text: pg.buf, obs: pg.obs, conf: pg.conflict, ack: v, took: took }) } }
  pure def up1(kind: str, p: int, t: int, bv: int, ro: int): Up =
    { kind: kind, p: p, q: 0, t: t, t2: 0, bv: bv, bv2: 0, ro: ro, cur: true }
  // (page, text) pairs a request carries for the backend to take.
  pure def carries(u: Up): Set[(int, int)] =
    if (u.kind == "submit") Set((u.p, u.t)) else if (u.kind == "op") Set((u.p, u.t), (u.q, u.t2)) else Set()

  // s3.2: whether gt holds back k's save. MRF: a referrer ignores its gate. MRD: src's wait omits the referrers.
  pure def receivers(gt: Gate): Set[int] = gt.moves.map(move => move._1)
  pure def sources(gt: Gate): Set[int] = gt.moves.map(move => move._2)
  pure def gateSource(gt: Gate, k: int): int =
    gt.moves.fold(NONE, (src, move) => if (move._1 == k) move._2 else src)
  pure def gates1(gt: Gate, k: int): bool =
    gt.open.contains(k) and not(receivers(gt).contains(k)) and not(MUTANT == "MRF" and not(sources(gt).contains(k)))
      and (gt.open.intersect(receivers(gt)) != Set()
        or (sources(gt).contains(k) and gt.open.exclude(sources(gt)) != Set() and MUTANT != "MRD"))
  pure def gated(sys: Sys, k: int): bool = sys.gates.foldl(false, (acc, gt) => acc or gates1(gt, k))
  pure def canDraft(sys: Sys): bool = sys.owners.contains(0) and sys.draftOK
  pure def member(op: Op, p: int): bool = op.records.get(p).bytes != NONE
  pure def newest(sys: Sys, op: Op, p: int): bool = member(op, p) and sys.drafts.get(p) == op.records.get(p)
  // A text for a page that had no file.
  pure def makesPage(d: Draft): bool = d.bytes != NONE and d.bytes != ABSENT and d.base == ABSENT
  // Whether op still has to write p, by the running order (an operation without moves has none). A rename that was
  // given up, or is done, owes nothing, whatever is typed on its pages since (MGivenUpOwes: the pages alone tell).
  pure def stillWrites(sys: Sys, op: Op, p: int): bool = MUTANT == "MGivenUpOwes" or op.moves == Set() or sys.gates.foldl(false,
    (found, gt) => found or (gt.open.contains(p) and gt.vers.get(p) == op.records.get(p).ver))
  // A save of the operation is still to publish: a page at risk that does not wait for the user, as the operation left it, or
  // a page it makes that has no file yet, whatever was typed on it since.
  pure def owed(sys: Sys, op: Op, p: int): bool = {
    val pg = sys.pages.get(p)
    member(op, p) and pg.held and pg.risk and not(pg.conflict) and pg.base != UNKNOWN
      and (pg.ver == op.records.get(p).ver or (makesPage(draftEntry(pg)) and MUTANT != "MMadeForgotten"))
      and stillWrites(sys, op, p) }
  // Text typed on a page the operation removes: its save still looks at the new page, and a start needs the operation
  // for that until the page's own record says it asks the user.
  pure def looks(sys: Sys, op: Op, p: int): bool = {
    val pg = sys.pages.get(p)
    op.records.get(p).bytes == ABSENT and pg.held and pg.risk and pg.buf != ABSENT
      and (not(pg.conflict) or pg.base == UNKNOWN) and sys.drafts.get(p).base != UNKNOWN
      and (pg.base == UNKNOWN or sys.carried.get(p) != NOCARRY or MUTANT == "MGivenUpOwes") }
  pure def owes(sys: Sys, op: Op): bool = PAGES.exists(p => owed(sys, op, p) or looks(sys, op, p))
  pure def retained(sys: Sys, p: int): bool =
    sys.ops.foldl(false, (found, op) => found or (member(op, p) and owes(sys, op)))
  // The newest record of p in ops.
  pure def recorded(ops: List[Op], p: int): Draft =
    ops.foldl(NODRAFT, (d, op) => if (member(op, p) and op.records.get(p).ver >= d.ver) op.records.get(p) else d)
  // The operations gone leave, ops are what stays, and the pages of left have their record there.
  pure def takeOut(sys: Sys, gone: List[Op], ops: List[Op], left: Set[int]): Sys =
    { ...sys, ops: ops, drafts: PAGES.mapBy(q =>
        if (not(left.contains(q)) and gone.foldl(false, (found, op) => found or newest(sys, op, q))
            and not(sys.pages.get(q).risk)) recorded(ops, q)
        else sys.drafts.get(q)) }
  // Records of p leave: the operations of p that owe nothing go whole. Only what is still at risk
  // outlives them, a removal that waits for the user too; what is on the disk does not.
  pure def retire(sys: Sys, p: int): Sys = {
    pure def leaves(op: Op): bool = member(op, p) and not(owes(sys, op))
    takeOut(sys, filterOps(sys.ops, op => leaves(op)), filterOps(sys.ops, op => not(leaves(op))), Set()) }
  // The operations that are over, or whose page another one took, leave: what they still owe stays one operation's
  // without moves, any other text at risk is its page's own.
  pure def absorb(sys: Sys, over: Op => bool): Sys = {
    val gone = filterOps(sys.ops, op => over(op))
    val ops = filterOps(sys.ops, op => not(over(op)))
    val left = PAGES.filter(p => recorded(ops, p) == NODRAFT and gone.foldl(false, (found, op) => found
      or (owed(sys, op, p) and (newest(sys, op, p) or makesPage(draftEntry(sys.pages.get(p)))))))
    val kept = { moves: Set(), records: PAGES.mapBy(p => if (left.contains(p)) recorded(gone, p) else NODRAFT) }
    takeOut(sys, gone, if (left == Set() or MUTANT == "MMadeOnce") ops else List(kept).concat(ops), left) }
  // The old pages op still has to take away, each with its new page, which is not written yet.
  pure def carries1(sys: Sys, op: Op): int -> (int, int) =
    op.moves.filter(m => sys.pages.get(m._2).held).fold(sys.carried, (acc, m) => acc.set(m._2, (m._1, NONE)))
  // An operation's record, over the pages and drafts it leaves. A page belongs to one record: an older operation
  // gives up the pages this one takes (MTwoRecords: it keeps them).
  pure def install(sys: Sys, moves: int -> int, footprint: Set[int]): Sys = {
    val op = { moves: moves.keys().map(dst => (dst, moves.get(dst))),
      records: PAGES.mapBy(p => if (footprint.contains(p)) draftEntry(sys.pages.get(p)) else NODRAFT) }
    val both = { ...sys, ops: sys.ops.append(op), carried: carries1(sys, op) }
    if (MUTANT == "MTwoRecords") both
    else absorb(both, o => o != op and footprint.exists(p => member(o, p))) }
  // A removal that leaves with its operation's record is no promise any more: no text goes with it.
  pure def ended(promise: int -> Promise, before: int -> Draft, after: int -> Draft): int -> Promise =
    PAGES.filter(q => before.get(q).bytes == ABSENT and after.get(q) == NODRAFT).fold(promise, (acc, q) =>
      if (acc.get(q).saved) acc else acc.set(q, endPromise(acc.get(q), acc.get(q).ver)))
  // D4 with no chaining: an operation over any page of a running order (witnessed ones included) waits.
  pure def touches(sys: Sys, ks: Set[int]): bool =
    sys.gates.foldl(false, (acc, gt) => acc or ks.exists(k => gt.vers.get(k) != NONE))
  // The old page of the running move whose unwritten new page is k.
  pure def partner(sys: Sys, k: int): int =
    sys.gates.foldl(NONE, (acc, gt) => if (receivers(gt).contains(k) and gt.open.contains(k)) gateSource(gt, k) else acc)
  // q is as the operation that gave its pages the versions vers made it: nothing newer waits there.
  pure def asMade(sys: Sys, vers: int -> int, q: int): bool = vers.get(q) != NONE and vers.get(q) == sys.pages.get(q).ver
  // The old page still has its text: its file is there and holds what the operation found (MGiveUpGone: a file that is
  // not there holds it too), and nothing newer waits there (MGiveUpTyped). The new page's text is not compared: the
  // operation may have changed it. A start that stops an operation asks the same.
  pure def keeps(sys: Sys, vers: int -> int, src: int): bool =
    sys.pages.get(src).held and sys.pages.get(src).base == sys.disk.get(src)
      and (asMade(sys, vers, src) or MUTANT == "MGiveUpTyped")
      and (sys.disk.get(src) != ABSENT or MUTANT == "MGiveUpGone")
  // The versions the running rename whose unwritten new page is k gave its pages.
  pure def renameOf(sys: Sys, k: int): int -> int = sys.gates.foldl(PAGES.mapBy(_ => NONE), (vers, gt) =>
    if (receivers(gt).contains(k) and gt.open.contains(k)) gt.vers else vers)
  // The other pages of that rename, still as it made them: giving k up gives them up too, but another new page only
  // while its old page still has its text.
  pure def madeWith(sys: Sys, k: int): Set[int] = PAGES.filter(q => q != k and asMade(sys, renameOf(sys, k), q)
    and sys.pages.get(q).held and dirty(sys.pages.get(q)))
  pure def givenUp(sys: Sys, k: int): Set[int] = if (MUTANT == "MGiveUpOne") Set() else madeWith(sys, k).filter(q => {
    val src = partner(sys, q)
    src == NONE or keeps(sys, renameOf(sys, k), src) })
  // q's witness at version ver: q leaves every order that installed it at ver or earlier; an emptied order ends.
  // A new page's witness is what taking its old page's file away rests on (carried): the text published there last.
  pure def discharge(sys: Sys, q: int, ver: int, bytes: int): Sys =
    { ...sys, carried: PAGES.mapBy(src =>
        if (src == q) NOCARRY
        else if (sys.carried.get(src)._1 == q) (q, bytes)
        else sys.carried.get(src)),
      gates: sys.gates.foldl(List(), (acc, gt) => {
        val ng = if (gt.vers.get(q) != NONE and ver >= gt.vers.get(q)) { ...gt, open: gt.open.exclude(Set(q)) } else gt
        if (ng.open == Set()) acc else acc.append(ng) }) }
  // k no longer is what its rename made of it. An unwritten new page ends the whole order; another page leaves it.
  pure def ends(gt: Gate, k: int): bool = receivers(gt).contains(k) and gt.open.contains(k) and MUTANT != "MGiveUpOne"
  pure def discarded(sys: Sys, k: int): Sys =
    { ...sys, carried: PAGES.mapBy(src =>
        if (src == k or sys.gates.foldl(false, (found, gt) => found or (ends(gt, k) and sources(gt).contains(src)))) NOCARRY
        else sys.carried.get(src)),
      gates: sys.gates.foldl(List(), (acc, gt) => {
        val ng = { ...gt, open: if (ends(gt, k)) Set() else gt.open.exclude(Set(k)) }
        if (ng.open == Set()) acc else acc.append(ng) }) }
  pure def oblPublished(obl: Set[(int, int, int, int)], q: int, ver: int): Set[(int, int, int, int)] =
    obl.filter(o => not(o._2 == q and ver >= o._3))
  pure def oblDiscarded(sys: Sys, obl: Set[(int, int, int, int)], k: int): Set[(int, int, int, int)] = {
    val ended = sys.gates.foldl(Set(), (acc, gt) => if (ends(gt, k)) acc.union(receivers(gt)) else acc)
    obl.filter(o => not(o._1 == k or o._2 == k or ended.contains(o._4))) }
  pure def unrename(r: Set[(int, int)], ks: Set[int]): Set[(int, int)] = r.filter(x => not(ks.contains(x._1) or ks.contains(x._2)))

  // The files' dates after a step: a page's file is written by a rename or another program, its draft by a draft
  // write; a flushed file keeps its date across a power cut (power itself says which date is left).
  pure def dated(a: Sys, b: Sys, name: str): Sys = if (name == "power") b else {
    // A start keeps a cut-off operation's texts under the date of its record.
    val recorded = PAGES.filter(p => name != "launch" and b.drafts.get(p) != a.drafts.get(p))
    val written = PAGES.filter(p => b.disk.get(p) != a.disk.get(p) or (name == "rename" and a.job.p == p))
    val flushed = PAGES.filter(p => b.stable.get(p) != a.stable.get(p)
      or (name == "dirSync" and a.job.p == p and b.stable.get(p) == b.disk.get(p) and not(RACES.contains("weak"))))
    val later = a.later.union(written).exclude(recorded).filter(p => b.drafts.get(p).bytes != NONE)
    { ...b, later: later, laterStable: a.laterStable.union(flushed).intersect(later) }
  }

  // Every step goes through here. It pushes each changed page to the window that shows it, and keeps the
  // ghost. Ghost rule: when a step other than a user action turns a dirty page clean, Tine shows the user its
  // text as saved, so the buffer text becomes the page's promise. On the spec only a Published save does that
  // (with its own saved promise); any other way is not a guarded rename by Tine (saved = false).
  action commit(nsys: Sys, ng: Ghost, name: str): bool = {
    val np = PAGES.mapBy(p => {
      val a = s.pages.get(p)
      val b = nsys.pages.get(p)
      if (not(ng.mine.contains(p)) and a.held and dirty(a) and b.held and clean(b) and b.buf == a.buf)
        ack(ng.promise.get(p), b.buf, b.ver, false, 0)
      else ng.promise.get(p) })
    val mb = PAGES.mapBy(p => {
      val a = s.pages.get(p)
      val b = nsys.pages.get(p)
      val m = nsys.mb.get(p)
      val wp = nsys.w.get(p)
      if (nsys.alive and (wp.on or wp.sent) and (a.ver != b.ver or a.buf != b.buf or a.obs != b.obs
          or a.conflict != b.conflict or a.held != b.held))
        { on: true, held: b.held, ver: b.ver, text: b.buf, obs: b.obs, conf: b.conflict, ack: if (m.on) m.ack else -1, took: m.on and m.took }
      else m })
    all {
      s' = { ...dated(s, nsys, name), mb: mb },
      // G: a window's text (received or typed) is seen. A conflict's file bytes are seen only once the user
      // resolves against them (wResolve): shown in the conflict view, they are not yet decided on.
      g' = { ...ng, promise: np, mine: Set(),
             texts: PAGES.fold(ng.texts, (acc, p) => val b = nsys.pages.get(p) if (b.held) acc.put(b.ver, b.buf) else acc),
             seen: PAGES.mapBy(p => { val w = nsys.w.get(p)
               ng.seen.get(p).union(Set(w.text).filter(x => w.on and (x == ABSENT or TEXTS.contains(x)))) }),
             bad: ng.bad.union(if (PAGES.forall(p => keptB(p, nsys, np, ng.mine, name))) Set() else Set("B-unsaved-replaced"))
                        .union(if (PAGES.forall(p => keptW(p, nsys, ng.owed, name))) Set() else Set("B'-window-replaced")) },
    }
  }

  // ================================================================ init
  pure val initDisk: int -> int = PAGES.mapBy(p => if (p == 0) 1 else if (p == 1) 2 else ABSENT)
  action init = all {
    s' = { alive: true, claimed: Set(), disk: initDisk, stable: initDisk,
      drafts: PAGES.mapBy(_ => NODRAFT), trash: PAGES.mapBy(_ => Set()), trashStable: PAGES.mapBy(_ => Set()), pages: PAGES.mapBy(_ => NOPAGE), job: NOJOB,
      w: PAGES.mapBy(_ => NOW), mb: PAGES.mapBy(_ => NOMAIL), up: List(), gates: List(),
      ops: List(), carried: PAGES.mapBy(_ => NOCARRY), owners: Set(0), draftOK: true, later: Set(), laterStable: Set() },
    g' = { vc: 0, promise: PAGES.mapBy(_ => NOPROMISE), ext: PAGES.mapBy(_ => 0),
      wrote: PAGES.mapBy(_ => Set()), owed: Set(), guard: false,
      seen: PAGES.mapBy(_ => Set()), mine: Set(), opRead: PAGES.mapBy(_ => Set()), removed: PAGES.mapBy(_ => Set()), delDurable: PAGES.mapBy(_ => Set()),
      doomed: PAGES.mapBy(_ => NONE),
      obl: Set(), renamed: Set(), orderOk: true, texts: Map(), bad: Set() },
  }

  // ================================================================ the window (user actions and requests)
  action wOpen(p: int): bool = { val a = s.w.get(p)
    all { s.alive, not(a.on), not(a.sent),
      commit({ ...s, w: s.w.set(p, { ...NOW, sent: true }), up: s.up.append(up1("open", p, 0, 0, NONE)) }, g, "wOpen") } }

  action wEdit(p: int, v: int): bool = { val a = s.w.get(p)
    all { s.alive, a.on, v != a.text, commit({ ...s, w: s.w.set(p, { ...a, text: v, pend: true }) }, g, "wEdit") } }

  // Unsent input goes to the backend, one request per page at a time (debounced in the code).
  action wSend(p: int): bool = { val a = s.w.get(p)
    all { s.alive, a.on, a.pend, not(a.sent),
      commit({ ...s, w: s.w.set(p, { ...a, pend: false, sent: true }), up: s.up.append(up1("submit", p, a.text, a.bv, NONE)) },
        { ...g, owed: g.owed.union(Set((p, a.text))) }, "wSend") } }

  // Conflict resolution: the user approves bytes v against the disk bytes they were shown (keep mine: v = text).
  action wResolve(p: int, v: int): bool = { val a = s.w.get(p)
    all { s.alive, a.on, a.conf, not(a.sent),
      commit({ ...s, w: s.w.set(p, { ...a, text: v, pend: false, sent: true }), up: s.up.append(up1("submit", p, v, a.bv, a.obs)) },
        { ...g, owed: g.owed.union(Set((p, v))), seen: g.seen.set(p, g.seen.get(p).union(Set(a.obs).filter(x => x == ABSENT or TEXTS.contains(x)))) }, "wResolve") } }

  // Discard / reload from disk: the user drops what the page holds.
  action wDiscard(p: int): bool = { val a = s.w.get(p)
    all { s.alive, a.on, not(a.sent),
      commit({ ...s, w: s.w.set(p, { ...a, pend: false, sent: true }), up: s.up.append(up1("discard", p, 0, a.bv, NONE)) }, g, "wDiscard") } }

  // A move of text from src to dst, as one request: both new texts with the versions they were made from.
  action wOp(src: int, dS: int, dD: int): bool = wOpTo(src, 1 - src, dS, dD)
  action wOpTo(src: int, dst: int, dS: int, dD: int): bool = {
    val a = s.w.get(src)
    val b = s.w.get(dst)
    all { s.alive, src != dst, a.on, b.on, not(a.pend), not(a.sent), not(b.pend), not(b.sent), dS != a.text, dD != b.text,
      commit({ ...s, w: s.w.set(src, { ...a, text: dS, sent: true }).set(dst, { ...b, text: dD, sent: true }),
        up: s.up.append({ kind: "op", p: src, q: dst, t: dS, t2: dD, bv: a.bv, bv2: b.bv, ro: NONE, cur: true }) },
        { ...g, owed: g.owed.union(Set((src, dS), (dst, dD))) }, "wOp") } }

  action wClose(p: int): bool = { val a = s.w.get(p)
    all { s.alive, a.on, not(a.pend), not(a.sent),
      commit({ ...s, w: s.w.set(p, NOW), up: s.up.append(up1("close", p, 0, 0, NONE)) }, g, "wClose") } }

  // The window reads its mail. An answer to its request: the request is done; the shown text is replaced
  // only if nothing was typed since (an open that failed leaves the page closed, with an error). A push:
  // shown only when nothing is typed or on its way (MWA: also over unsent input).
  action wRecv(p: int): bool = { val m = s.mb.get(p); val a = s.w.get(p)
    all { s.alive, m.on,
      val isAck = (m.ack >= 0 or MUTANT == "MAK") and a.sent
      val na =
        if (isAck and not(m.held)) NOW
        // Text typed while a request was on its way was typed on the window's text. It moves to the request's
        // version only if the backend took that text (an applied submit or move); after a discard or a refused
        // move it keeps its version, and so becomes a conflict if sent. MDA: it moves to the version regardless.
        else if (isAck and a.pend) { ...a, sent: false, bv: if (m.took or MUTANT == "MDA") m.ack else a.bv, obs: m.obs, conf: m.conf }
        else if (isAck) { on: true, text: m.text, bv: m.ver, pend: false, sent: false, obs: m.obs, conf: m.conf }
        else if (a.on and not(a.sent) and (not(a.pend) or MUTANT == "MWA")) { ...a, text: m.text, bv: m.ver, obs: m.obs, conf: m.conf }
        else if (a.on) { ...a, obs: m.obs, conf: m.conf }
        else a
      commit({ ...s, w: s.w.set(p, na), mb: s.mb.set(p, NOMAIL) }, g, if (isAck) "wAck" else "wRecv") } }

  // ================================================================ the backend: window requests, in order
  // An open reads the file; a read can fail (permissions, I/O error): the open is refused visibly.
  action upOpen(sys: Sys, m: Up, ok: bool, rok: bool): bool = {
    val pg = sys.pages.get(m.p)
    val d = s.disk.get(m.p)
    val v1 = g.vc + 1
    val np = if (pg.held or not(rok)) pg else { ...NOPAGE, held: true, buf: d, base: d, obs: d, ver: v1 }
    commit(ackMail({ ...sys, pages: sys.pages.set(m.p, np) }, m.p, ok, np.ver, false),
      if (np.ver == v1) { ...g, vc: v1 } else g, if (pg.held or rok) "uOpen" else "uOpenFail") }

  // §6.3: a clean page whose view closes is retired (MCL: also a dirty page not at risk).
  action upClose(sys: Sys, m: Up): bool = {
    val pg = sys.pages.get(m.p)
    val go = pg.held and (clean(pg) or (MUTANT == "MCL" and not(pg.risk)))
    commit(if (go) { ...sys, pages: sys.pages.set(m.p, NOPAGE) } else sys, g, "uClose") }

  // Discard: the buffer takes the disk bytes (a failed read refuses it visibly).
  // What a page at version v and its promise become when the user drops what the page holds.
  def tookDisk(sys: Sys, p: int, v: int): Page = {
    val pg = sys.pages.get(p)
    val d = s.disk.get(p)
    { ...pg, buf: d, base: d, ver: v, obs: d, conflict: false, typed: false,
      risk: pg.risk and (d == pg.buf or d == s.drafts.get(p).bytes) and MUTANT != "MDE" } }
  def tookPromise(p: int, v: int): Promise = {
    val pr = g.promise.get(p)
    if (pr.on and not(pr.saved and g.ext.get(p) > pr.ep) and pr.bytes == s.disk.get(p)) pr else endPromise(pr, v) }
  action upDiscard(sys: Sys, m: Up, ok: bool, rok: bool): bool = {
    val pg = sys.pages.get(m.p)
    val d = s.disk.get(m.p)
    val v1 = g.vc + 1
    val pr = g.promise.get(m.p)
    // A discard claims no durability: Tine cannot tell whether the bytes it reads are durable (its own
    // Uncertain or interrupted save, or another program's write that a power cut may revert). So a page at
    // risk whose buffer or draft holds the very bytes it reads stays at risk, and Tine saves them itself before
    // the draft goes (MDE: it does not). A discard showing a live promise's bytes leaves that promise as it is;
    // any other promise ends: the user chose the disk's bytes. (A promise an external write already ended,
    // which A exempts, stays ended.)
    val hold = pg.risk and (d == pg.buf or d == s.drafts.get(m.p).bytes) and MUTANT != "MDE"
    val nw = { ...pg, buf: d, base: d, ver: v1, obs: d, conflict: false, risk: hold, typed: false }
    val live = pr.on and not(pr.saved and g.ext.get(m.p) > pr.ep)
    val npr = if (live and pr.bytes == d) pr else endPromise(pr, v1)
    // s3.2: a Discard of a running rename's unwitnessed destination gives up the whole rename. Every other page
    // that still is as the rename made it takes its own disk bytes the same way, at the versions after v1 (all
    // reads must succeed); newer input typed into one of them stays. The gates and the ghost's obligations follow.
    val others = givenUp(sys, m.p)
    val vers = PAGES.mapBy(q => v1 + 1 + others.filter(o => o < q).size())
    val pages1 = others.fold(sys.pages.set(m.p, nw), (acc, q) => acc.set(q, tookDisk(sys, q, vers.get(q))))
    val prom1 = others.fold(g.promise.set(m.p, npr), (acc, q) => acc.set(q, tookPromise(q, vers.get(q))))
    if (not(pg.held)) commit(sys, { ...g, bad: g.bad.union(Set("request-to-unheld")) }, "uDiscard")
    // It names the text it throws away: one given for another version decides nothing.
    else if (not(rok) or m.bv != pg.ver) commit(ackMail(sys, m.p, ok, pg.ver, false), g, "uDiscardFail")
    else commit(ackMail(discarded({ ...sys, pages: pages1 }, m.p), m.p, ok, v1, false),
      { ...g, vc: v1 + others.size(), promise: prom1, mine: others.union(Set(m.p)), obl: oblDiscarded(sys, g.obl, m.p),
        doomed: PAGES.mapBy(q => if (q == m.p or others.contains(q)) NONE else g.doomed.get(q)) },
      "uDiscard") }

  // The text a window typed on, which it sends along.
  def typedOn(bv: int): int = if (g.texts.keys().contains(bv)) g.texts.get(bv) else UNKNOWN
  // The files that text typed on a page shown empty now stands over (the ghost `doomed`).
  def typedOnDeleted(sys: Sys, ps: Set[int]): int -> int = PAGES.mapBy(q =>
    if (ps.contains(q) and sys.pages.get(q).buf == ABSENT and sys.carried.get(q) == NOCARRY and sys.disk.get(q) != ABSENT)
      sys.disk.get(q)
    else g.doomed.get(q))

  // B'(2): a submitted text becomes the page's buffer.
  action upSubmit(sys: Sys, m: Up, ok: bool): bool = {
    val pg = sys.pages.get(m.p)
    val v1 = g.vc + 1
    val resolve = m.ro != NONE
    val nw = if (resolve and MUTANT != "MIS") { ...pg, buf: m.t, base: m.ro, typed: true, ver: v1, conflict: pg.obs != m.ro, risk: pg.risk or pg.obs != m.ro }
             else submitTo(pg, m.t, m.bv, v1, typedOn(m.bv), sys.carried.get(m.p) != NOCARRY)
    val stale = not(resolve) and m.bv != pg.ver
    val taken = if (nw.buf == m.t) Set() else Set("B'-submit-not-taken")
    // MDO: the request also drops the other page's buffer.
    val pages = if (MUTANT == "MDO") PAGES.mapBy(q => if (q == m.p) nw else NOPAGE) else sys.pages.set(m.p, nw)
    if (not(pg.held)) commit(sys, { ...g, bad: g.bad.union(Set("request-to-unheld")) }, "uSubmit")
    else {
      // Text typed on a page a rename is to remove ends that removal and waits for nothing (MTypedWaits: it waits).
      // Its save still looks at the new page (MTypedNoLook: it does not).
      val back = pg.buf == ABSENT and nw.buf != ABSENT and MUTANT != "MTypedWaits"
      val left = discarded(sys, m.p)
      val kept = if (not(back)) sys else if (MUTANT == "MTypedNoLook") left else { ...left, carried: sys.carried }
      commit(ackMail({ ...kept, pages: pages }, m.p, ok, v1, nw.buf == m.t),
      { ...g, vc: v1, mine: if (stale) Set() else Set(m.p), owed: g.owed.exclude(Set((m.p, m.t))), bad: g.bad.union(taken),
              obl: if (back) oblDiscarded(sys, g.obl, m.p) else g.obl,
              doomed: if (resolve) g.doomed.set(m.p, NONE) else typedOnDeleted(sys, Set(m.p)) },
      if (resolve) "uResolve" else if (stale) "uStale" else "uSubmit") } }

  // A move: the receiving page's new text is written to the draft store first (dok: that write succeeded),
  // then both pages take their new texts, each like a submit. The receiver is at risk until it is saved, so
  // its draft stays. If the draft write fails, the move is refused and nothing changes. MOD: the move goes
  // ahead without the receiver's draft.
  // A move made on a version the backend has moved past (either page) is refused whole, like a failed draft
  // write: half-applying it would leave the moved text only as the receiver's conflict (Fable F1). MSM: the
  // stale page becomes a conflict and the other is applied.
  // The ghost acknowledges the move when it is applied: the receiver's new text is promised from then on.
  action upOp(sys: Sys, m: Up, ok: bool, dok: bool): bool = {
    val src = m.p
    val dst = m.q
    val a = sys.pages.get(src)
    val b = sys.pages.get(dst)
    val vD = g.vc + 1
    val vS = g.vc + 2
    val nb = { ...submitTo(b, m.t2, m.bv2, vD, typedOn(m.bv2), sys.carried.get(dst) != NOCARRY), risk: true }
    val na = submitTo(a, m.t, m.bv, vS, typedOn(m.bv), sys.carried.get(src) != NOCARRY)
    val stale = Set(src, dst).filter(p => if (p == src) m.bv != a.ver else m.bv2 != b.ver)
    val drafted = if (MUTANT == "MOD") sys.drafts else sys.drafts.set(dst, draftEntry(nb))
    val owed = g.owed.exclude(Set((src, m.t), (dst, m.t2)))
    if (not(a.held) or not(b.held)) commit(sys, { ...g, bad: g.bad.union(Set("request-to-unheld")) }, "uOp")
    else if (not(canDraft(sys)) or (not(dok) and MUTANT != "MOD") or (stale != Set() and MUTANT != "MSM"))
      commit(ackMail(ackMail(sys, dst, ok, b.ver, false), src, ok, a.ver, false), { ...g, owed: owed }, "uOpRefused")
    else commit(ackMail(ackMail({ ...sys, drafts: drafted, pages: sys.pages.set(dst, nb).set(src, na) }, dst, ok, vD, nb.buf == m.t2), src, ok, vS, na.buf == m.t),
      { ...g, vc: vS, owed: owed, mine: Set(src, dst).exclude(stale), doomed: typedOnDeleted(sys, Set(src, dst)),
              wrote: g.wrote.set(dst, g.wrote.get(dst).union(Set((m.t2, vD)))),
              promise: g.promise.set(dst, ack(g.promise.get(dst), m.t2, vD, false, 0)),
              bad: g.bad.union(if (nb.buf == m.t2 and na.buf == m.t) Set() else Set("B'-submit-not-taken")) },
      if (stale == Set()) "uOp" else "uOpStale") }

  action deliverUp(rok: bool): bool = all { s.alive, s.up.length() > 0,
    val m = s.up.head()
    val rest = { ...s, up: s.up.tail() }
    all { not(locked(m.p)), m.kind != "op" or not(locked(m.q)), m.kind != "discard" or not(givenUp(s, m.p).exists(q => locked(q))),
      if (m.kind == "open") upOpen(rest, m, m.cur, rok)
      else if (m.kind == "close") upClose(rest, m)
      else if (m.kind == "discard") upDiscard(rest, m, m.cur, rok)
      else if (m.kind == "op") upOp(rest, m, m.cur, rok)
      else upSubmit(rest, m, m.cur) } }

  // ================================================================ the backend: reads, saves, drafts
  // A read of a held page (watcher hint or rescan) applied at once. A failed read changes nothing (stutter).
  // s2.1 (2026-10-09): any read that changes the page, also one equal to the last read (s2 required
  // d != obs, which skipped a read after Tine's own save of bytes another program then wrote back).
  action observe(p: int): bool = { val pg = s.pages.get(p); val d = s.disk.get(p); val v1 = g.vc + 1
    val nw = table(pg, d, v1)
    all { s.alive, pg.held, not(locked(p)), nw != pg,
      commit({ ...s, pages: s.pages.set(p, nw) }, { ...g, vc: if (nw.ver == v1) v1 else g.vc }, "observe") } }

  // §4.1 guarded publish: temp file written and fsynced, guard check, rename, directory fsync.
  // s3.2: a page a running rename holds back does not start its save; orderOk records a save started early.
  action flush(p: int): bool = { val pg = s.pages.get(p)
    val claimedCreate = pg.base == ABSENT and s.claimed.contains(p)
    all { s.alive, not(s.job.on), pg.held, not(pg.conflict), pg.buf != ABSENT, dirty(pg), not(gated(s, p)),
      not(claimedCreate) or MUTANT == "MNC",
      commit({ ...s, job: { on: true, p: p, bytes: pg.buf, base: pg.base, ver: pg.ver, phase: 1, ep: 0 } },
        { ...g, orderOk: g.orderOk and not(g.obl.exists(o => o._1 == p)),
          bad: g.bad.union(if (claimedCreate) Set("plain-create-over-claim") else Set()) }, "flush") } }

  // The guard: the target must hold exactly the base; otherwise the read becomes an observation (Mismatch).
  // MC / MC1: the guard passes anyway.
  action check = all { s.alive, s.job.on, s.job.phase == 1,
    val p = s.job.p
    val d = s.disk.get(p)
    val v1 = g.vc + 1
    // Whatever takes the old page's file away looks first: its new page's file must hold the text Tine published
    // there, else the old page stays beside it. A removal takes its own file's bytes again; typed text asks the user.
    val beside = s.carried.get(p)._2 != NONE and s.disk.get(s.carried.get(p)._1) != s.carried.get(p)._2
    if (d != s.job.base and MUTANT != "MC" and MUTANT != "MC1") {
      val nw = table(s.pages.get(p), d, v1)
      val ns = { ...s, job: NOJOB, pages: s.pages.set(p, nw) }
      // MCV: a save that ends without publishing discharges the page's gates.
      commit(if (MUTANT == "MCV") discharge(ns, p, s.job.ver, s.job.bytes) else ns, { ...g, vc: if (nw.ver == v1) v1 else g.vc }, "mismatch")
    } else if (beside and MUTANT != "MSkipPrecheck")
      commit({ ...discarded(s, p), job: NOJOB, pages: s.pages.set(p, if (s.job.bytes == ABSENT) tookDisk(s, p, v1)
          else table({ ...s.pages.get(p), base: UNKNOWN }, d, v1)) },
        { ...g, vc: if (s.job.bytes == ABSENT) v1 else g.vc, obl: oblDiscarded(s, g.obl, p),
          promise: if (s.job.bytes == ABSENT) g.promise.set(p, tookPromise(p, v1)) else g.promise }, "beside")
    else commit({ ...s, job: { ...s.job, phase: 2 } },
      { ...g, guard: d == s.job.base, orderOk: g.orderOk and not(beside) }, "check") }

  // C: the rename follows a guard check that found the base (R1 allows only a write after that check).
  // G: the bytes the guard check found (the save's base; R1 writes after the check are C's accepted race)
  // were shown to the user or written by Tine, unless the save writes those same bytes.
  action rename = all { s.alive, s.job.on, s.job.phase == 2,
    val p = s.job.p
    val violates = not(g.guard) or (s.disk.get(p) != s.job.base and not(RACES.contains("R1")))
    val b0 = s.job.base
    val unseen = g.guard and s.job.bytes != b0 and not(g.seen.get(p).contains(b0) or g.wrote.get(p).exists(w => w._1 == b0)
      or g.opRead.get(p).contains(b0))
    // s3: a save of "no file" (a delete) moves the file to the graph trash, in one rename of the file (MDT: it
    // removes it). The move becomes durable with the directory sync, like the path (dirSync, power).
    val del = s.job.bytes == ABSENT and s.disk.get(p) != ABSENT
    val ntrash = if (del and MUTANT != "MDT") s.trash.set(p, s.trash.get(p).union(Set(s.disk.get(p)))) else s.trash
    val ns = { ...s, disk: s.disk.set(p, s.job.bytes), trash: ntrash, job: { ...s.job, phase: 3, ep: g.ext.get(p) },
      pages: s.pages.set(p, { ...s.pages.get(p), base: s.job.bytes }) }
    // MPR: the witness is taken at the file step instead of the directory sync's Published.
    commit(if (MUTANT == "MPR") discharge(ns, p, s.job.ver, s.job.bytes) else ns,
      { ...g, guard: false, wrote: g.wrote.set(p, g.wrote.get(p).union(Set((s.job.bytes, s.job.ver)))),
              removed: if (del) g.removed.set(p, g.removed.get(p).union(Set(s.disk.get(p)))) else g.removed,
              bad: g.bad.union(if (violates) Set("C-overwrote-external") else Set())
                            .union(if (unseen) Set("G-overwrote-unseen") else Set())
                            // D: a deleted text is in its file or in the trash, also when typed on.
                            .union(if (s.job.bytes != ABSENT and s.job.bytes != b0 and g.doomed.get(p) == b0
                                       and s.disk.get(p) == b0 and not(s.trash.get(p).contains(b0)))
                                   Set("D-overwrote-deleted") else Set()) }, "rename") }

  // Directory fsync. On a weak filesystem it succeeds without making the rename durable (R3). A failure is
  // Uncertain. MRE: an Uncertain save is answered as clean.
  // s3.6: a text's save reads its file back, so it is Published only while the path holds that text; with another
  // program's bytes there it can only end Uncertain, and the next read makes the page a conflict. MRO: not compared.
  action dirSync(ok: bool): bool = all { s.alive, s.job.on, s.job.phase == 3,
    not(ok) or s.job.bytes == ABSENT or s.disk.get(s.job.p) == s.job.bytes or MUTANT == "MRO",
    val j = s.job
    val p = j.p
    val d = s.disk.get(p)
    val durable = ok and not(RACES.contains("weak")) and d == j.bytes
    val st = if (durable) s.stable.set(p, d) else s.stable
    val tst = if (durable and MUTANT != "MTS") s.trashStable.set(p, s.trash.get(p)) else s.trashStable
    val nw = if (not(ok) and MUTANT == "MRE") { ...s.pages.get(p), base: j.bytes, typed: false, risk: false }
             else onReply(s.pages.get(p), if (ok) "Published" else "Uncertain", j.bytes)
    val pr = g.promise.get(p)
    val ns = { ...s, stable: st, trashStable: tst, job: NOJOB, pages: s.pages.set(p, nw) }
    // s3.2: Published (ok, on a weak filesystem too) is the page's witness. MPR took it at the file step; MCV takes
    // it at any end.
    commit(if ((ok and MUTANT != "MPR") or MUTANT == "MCV") discharge(ns, p, j.ver, j.bytes) else ns,
      { ...g, promise: if (ok) g.promise.set(p, ack(pr, j.bytes, j.ver, true, j.ep)) else g.promise,
              obl: if (ok) oblPublished(g.obl, p, j.ver) else g.obl,
              delDurable: if (durable and j.bytes == ABSENT) g.delDurable.set(p, g.removed.get(p)) else g.delDurable }, "dirSync") }

  // A write error before the rename (temp write, sharing violation, failed read of the target).
  action saveFail = all { s.alive, s.job.on, s.job.phase <= 2,
    val np = s.pages.set(s.job.p, onReply(s.pages.get(s.job.p), "Failed", s.job.bytes))
    // MFailEnds: the failure gives up the operation the page belongs to, which a start had put back.
    val ns = if (MUTANT == "MFailEnds") { ...s, job: NOJOB, pages: np, gates: List(), ops: List(),
        drafts: PAGES.mapBy(p => if (retained(s, p)) NODRAFT else s.drafts.get(p)) }
      else { ...s, job: NOJOB, pages: np }
    commit(if (MUTANT == "MCV") discharge(ns, s.job.p, s.job.ver, s.job.bytes) else ns, { ...g, guard: false }, "saveFail") }

  // The draft store follows the page (one file per page; the newest state is written). A write can fail
  // (disk full; Martin 2026-10-05 ruling 5): nothing changes and the user sees a sticky error (a stutter).
  // MBD: a text typed on an older version is recorded with the current disk bytes as its base.
  pure def wantedDraft(sys: Sys, p: int): Draft = {
    val wanted = draftEntry(sys.pages.get(p))
    if (wanted.bytes == NONE and MUTANT != "MDropRetained" and retained(sys, p)) sys.drafts.get(p) else wanted
  }
  action draftSync(p: int): bool = { val e0 = wantedDraft(s, p)
    val e = if (MUTANT == "MBD" and e0.base == UNKNOWN) { ...e0, base: s.disk.get(p) } else e0
    all { s.alive, canDraft(s), s.drafts.get(p) != e,
      val ng = if (e.bytes != NONE) { ...g,
          wrote: g.wrote.set(p, g.wrote.get(p).union(Set((e.bytes, e.ver)))),
          promise: g.promise.set(p, ack(g.promise.get(p), e.bytes, e.ver, false, 0)) } else g
      val kept = if (e.bytes == NONE) retire(s, p) else s
      // A page's own record may be the older one of an operation that stays (none while a page has one record).
      val older = if (e.bytes == NONE and MUTANT != "MDropRetained") recorded(kept.ops, p) else e
      commit({ ...kept, drafts: kept.drafts.set(p, older) },
        { ...ng, promise: ended(ng.promise, s.drafts, kept.drafts) }, "draftWrite") } }

  // A page whose recovery record holds an older text (or whose text waited behind a slow save) is recorded before
  // its own save starts, so a kill during that save leaves the newer text on record. Only permitted, never required:
  // flush does not wait for it, so a page is saved also when no record can be written.
  action recordFirst(p: int): bool = { val pg = s.pages.get(p)
    all { s.alive, canDraft(s), pg.held, dirty(pg), not(pg.risk), not(pg.conflict), not(gated(s, p)),
      not(s.job.on and s.job.p == p),
      commit({ ...s, pages: s.pages.set(p, { ...pg, risk: true }) }, g, "recordFirst") } }

  // §6.4 graph switch / window close: every dirty page is put at risk (drafted); the switch happens only when
  // the window has sent everything, the backend has taken it, every page is clean or at risk, and the draft
  // store mirrors the pages exactly (NU2: a discarded edit is not kept). MX: a page at risk need not be drafted.
  action switchReq = all { s.alive, PAGES.exists(p => { val pg = s.pages.get(p); pg.held and dirty(pg) and not(pg.risk) }),
    commit({ ...s, pages: PAGES.mapBy(p => { val pg = s.pages.get(p) if (pg.held and dirty(pg)) { ...pg, risk: true } else pg }) }, g, "switchReq") }
  val canSwitch: bool = s.alive and not(s.job.on) and s.up.length() == 0 and PAGES.forall(p => {
    val pg = s.pages.get(p)
    val a = s.w.get(p)
    not(a.pend) and not(a.sent) and (not(pg.held) or clean(pg) or pg.risk)
      and (s.drafts.get(p) == (if (MUTANT == "MRejectRetainedSwitch") draftEntry(pg) else wantedDraft(s, p))
        or (MUTANT == "MX" and pg.held and pg.risk)) })
  action switchFin = all { canSwitch, commit(down(s), gDown(g), "switchFin") }

  // ================================================================ s3: page operations
  // A page operation is requested by a client (the window or the CLI) and applied by the backend in one step,
  // under the locks of every page it changes (it waits while a save holds one). It reads each page from its
  // buffer if the backend holds it, else from disk (loading it). Every page it changes must be clean: the
  // client saves first, and until then the operation is refused (D4; a refusal changes nothing, so it is not
  // a step here). Its new texts become ordinary edits, saved by ordinary guarded saves; an interrupted
  // operation is left partly done, each page safe on its own, and running it again completes it (D5).
  pure def opCur(sys: Sys, p: int): int = { val pg = sys.pages.get(p) if (pg.held) pg.buf else sys.disk.get(p) }
  // The page an operation edits, at version v with text t: a held page keeps its reads; a page not held is
  // loaded from disk first.
  pure def opEdit(sys: Sys, p: int, t: int, v: int): Page = {
    val pg = sys.pages.get(p)
    val d = sys.disk.get(p)
    val base = if (pg.held) pg else { ...NOPAGE, held: true, buf: d, base: d, obs: d }
    { ...base, buf: t, typed: true, ver: v } }
  // s3.1: the backend loads an unheld page before an operation that changes it: one read of its path, as its
  // own step (an open with no window: nothing is pushed). A failed read changes nothing (a stutter).
  action load(p: int): bool = { val pg = s.pages.get(p); val d = s.disk.get(p); val v1 = g.vc + 1
    all { s.alive, not(pg.held),
      commit({ ...s, pages: s.pages.set(p, { ...NOPAGE, held: true, buf: d, base: d, obs: d, ver: v1 }) },
        { ...g, vc: v1 }, "load") } }
  // s3.1: every page an operation changes must be held (loaded first). MUL: the s3 behaviour (an unheld page is
  // read from disk inside the operation's step), kept as a mutant for comparison; it is not a guarantee breach.
  def opHeld(ps: Set[int]): bool = MUTANT == "MUL" or ps.forall(p => s.pages.get(p).held)
  pure def opClean(sys: Sys, p: int): bool = { val pg = sys.pages.get(p) not(pg.held) or clean(pg) }
  def opFree(ps: Set[int]): bool = not(s.job.on and ps.contains(s.job.p))

  // Rename src to dst, rewriting the references in the pages refs to the texts rt. The page's text moves to
  // dst exactly like s2's move: the receiving page's new text is written to the draft store first and is at
  // risk until saved, and src's new text is "no file", also drafted and acknowledged, so an interrupted rename
  // completes at launch (MRN5: src's deletion neither drafted nor acknowledged, leaving a duplicate the rename
  // cannot be re-run over). Every page the operation changes is acknowledged: input the window typed on an
  // older version and sends later becomes a conflict over it (Lean s3 round 1 found B violated when src's
  // deletion was drafted but not acknowledged).
  // All the operation's drafts are written in one step: the implementation writes them as one file (one
  // versioned record per page; launch takes each page's newest record), so a crash or a failed write leaves all
  // of them or none. MRN1: dst not drafted. Each rewritten referring page is handled like dst: its
  // new text is drafted first and acknowledged, so an interrupted rename loses no rewrite that was applied
  // (MRN4: referrers not drafted). (A rewrite can still be superseded like any acknowledged text: input the
  // window typed on the older version and sends later becomes a conflict whose newer text replaces it.) dst must be free: no file and no text (no-clobber;
  // MRN3: an existing dst is overwritten). When src already has no file (a re-run after an interrupted
  // rename), only the references are rewritten. MRN1: no draft for dst. MRN2: a referring page that is not
  // clean is rewritten anyway.
  // Ghost: the operation may replace src, dst and the clean referring pages (D4: the client saved them; their
  // text is on disk). B checks any other page it replaces (MRN2: a referring page with unsaved input). Each
  // changed page records the bytes the operation computed its text from (G accepts replacing those): src and
  // the referrers their read; dst only "no file". Direct properties: the operation changes only clean pages
  // (D4-unclean-page-changed) and never a dst that exists (rename-clobbered-target).
  // What the model does not check (implementation obligations, SPEC-s3 §4): that each rewrite is computed from
  // the bytes read under the lock, and that every referring page is found. rt and refs are arbitrary here.
  action opRename(src: int, dst: int, refs: Set[int], rt: int -> int): bool = {
    val text = opCur(s, src)
    val full = text != ABSENT
    val named = if (full) Set(src, dst) else Set()
    val all3 = named.union(refs)
    val v = PAGES.mapBy(p => g.vc + 1 + p)
    val nd = { ...opEdit(s, dst, text, v.get(dst)), risk: true }
    val ns = { ...opEdit(s, src, ABSENT, v.get(src)), risk: true }
    val pages0 = if (full) s.pages.set(dst, nd).set(src, ns) else s.pages
    val nr = PAGES.mapBy(r => { ...opEdit(s, r, if (rt.keys().contains(r)) rt.get(r) else ABSENT, v.get(r)), risk: true })
    val pages = refs.fold(pages0, (acc, r) => acc.set(r, nr.get(r)))
    val drafted0 = if (not(full)) s.drafts
      else if (MUTANT == "MRN1") s.drafts.set(src, draftEntry(ns))
      else if (MUTANT == "MRN5") s.drafts.set(dst, draftEntry(nd))
      else s.drafts.set(dst, draftEntry(nd)).set(src, draftEntry(ns))
    val drafted = if (MUTANT == "MRN4") drafted0 else refs.fold(drafted0, (acc, r) => acc.set(r, draftEntry(nr.get(r))))
    val gotten = refs.map(r => (r, rt.get(r))).union(if (full) Set((dst, text)) else Set())
      .union(if (full and MUTANT != "MRN5") Set((src, ABSENT)) else Set())
    val read = PAGES.mapBy(p => g.opRead.get(p).union(
      if (p == dst and full) Set(opCur(s, dst)).filter(x => x == ABSENT)
      else if ((p == src and full) or refs.contains(p)) Set(s.pages.get(p)).map(pg => if (pg.held) pg.base else s.disk.get(p))
      else Set()))
    // s3.2: a full rename installs its order over the pages it changes, at their new versions, and the ghost records
    // the obligations it must honour: each referrer and src after dst, src after each referrer.
    val gate = { moves: Set((dst, src)), vers: PAGES.mapBy(p => if (all3.contains(p)) v.get(p) else NONE), open: all3 }
    val obl = refs.map(r => (r, dst, v.get(dst), dst)).union(refs.map(r => (src, r, v.get(r), dst)))
      .union(Set((src, dst, v.get(dst), dst)))
    all { s.alive, canDraft(s), src != dst, opFree(all3), opHeld(all3.union(Set(src))), refs.forall(r => r != src and r != dst),
      not(touches(s, refs.union(Set(src, dst)))),
      not(full) or opClean(s, src),
      not(full) or ((opCur(s, dst) == ABSENT and opClean(s, dst)) or MUTANT == "MRN3"),
      refs.forall(r => opClean(s, r) or MUTANT == "MRN2"),
      all3 != Set(),
      val after = install({ ...s, pages: pages, drafts: drafted }, if (full) Map(dst -> src) else Map(), all3)
      commit({ ...after, gates: if (full) s.gates.append(gate) else s.gates },
        { ...g, vc: g.vc + PAGES.size(), mine: named.union(refs.filter(r => opClean(s, r))), opRead: read,
          obl: if (full) g.obl.union(obl) else g.obl,
          renamed: unrename(g.renamed, Set(src, dst)).union(if (full and s.disk.get(src) != ABSENT) Set((src, dst)) else Set()),
          wrote: gotten.fold(g.wrote, (acc, e) => acc.set(e._1, acc.get(e._1).union(Set((e._2, v.get(e._1)))))),
          promise: ended(gotten.fold(g.promise, (acc, e) => acc.set(e._1, ack(acc.get(e._1), e._2, v.get(e._1), false, 0))),
            drafted, after.drafts),
          bad: g.bad.union(if (all3.forall(p => opClean(s, p))) Set() else Set("D4-unclean-page-changed"))
                    .union(if (full and opCur(s, dst) != ABSENT) Set("rename-clobbered-target") else Set()) },
        if (full) "opRename" else "opRenameRefs") } }

  // Delete: the page's new text is "no file", drafted and acknowledged like every page an operation changes
  // (so a crash before its save completes it at launch, and input the window typed on the older version and
  // sends later becomes a conflict over it; MDD: not drafted nor acknowledged, the Lean s3 round 1
  // counterexample to B). Its save moves the file to the graph trash. A page with no file has nothing to delete.
  action opDelete(p: int): bool = {
    val pg = s.pages.get(p)
    val v1 = g.vc + 1
    val np = { ...opEdit(s, p, ABSENT, v1), risk: MUTANT != "MDD" }
    all { s.alive, canDraft(s), opFree(Set(p)), opHeld(Set(p)), opClean(s, p), opCur(s, p) != ABSENT, not(touches(s, Set(p))),
      val after = { ...s, pages: s.pages.set(p, np) }
      commit(if (MUTANT == "MDD") after else install({ ...after, drafts: s.drafts.set(p, draftEntry(np)) }, Map(), Set(p)),
        { ...g, vc: v1, mine: Set(p), renamed: unrename(g.renamed, Set(p)), opRead: g.opRead.set(p, g.opRead.get(p).union(Set(if (pg.held) pg.base else s.disk.get(p)))),
          wrote: if (MUTANT == "MDD") g.wrote else g.wrote.set(p, g.wrote.get(p).union(Set((ABSENT, v1)))),
          promise: if (MUTANT == "MDD") g.promise else g.promise.set(p, ack(g.promise.get(p), ABSENT, v1, false, 0)) },
        "opDelete") } }

  // ================================================================ s3.3: one host operation (HostOp)
  // Every page change a feature makes (merge, trash, a Guide page, highlights, a sync-conflict fold, ...) is one
  // operation of the page host (specs/campaigns/2026-10-host-only-writer/DESIGN.md §3.1). eff: the pages it
  // changes and their new texts (ABSENT: a deletion). plan: the bytes the feature computed each new text from.
  // (dst, src): an optional move: dst's new text took src's text (a merge when dst has a file, a rename with no
  // rewritten reference when it has none), and src's new text is "no file"; NONE, NONE: no move.
  // Admission is opRename's: every page it changes is held (loaded first) and clean (D4), in no running order
  // (no chaining), and at the bytes the feature expected. A stale page is refused (Changed; the feature reads
  // again and replans): a refusal changes nothing, so it is not a step. Its new texts are drafted in one step and
  // acknowledged, as opRename's, so an interrupted operation completes at launch. A move installs opRename's
  // order with dst as destination and src as source (the other pages after dst, src's deletion last); an
  // operation with no move has no order: none of its new texts holds text it removes from another page.
  // Mutants: MEX the expected bytes are not checked; MAC an unclean page is changed; MAN the new texts are not
  // drafted; MAM a move installs no order.
  action opApply(eff: int -> int, plan: int -> int, dst: int, src: int): bool = all {
    dst != NONE or src == NONE,
    opApplyMoves(eff, plan, if (dst == NONE) Map() else Map(dst -> src))
  }
  action opApplyMoves(eff: int -> int, plan: int -> int, moves: int -> int): bool = {
    val ps = eff.keys()
    val destinations = moves.keys()
    val origins = destinations.map(dst => moves.get(dst))
    val mv = destinations != Set()
    val v = PAGES.mapBy(p => g.vc + 1 + p)
    val np = PAGES.mapBy(p => { ...opEdit(s, p, if (ps.contains(p)) eff.get(p) else ABSENT, v.get(p)), risk: true })
    val pages = ps.fold(s.pages, (acc, p) => acc.set(p, np.get(p)))
    val drafted = if (MUTANT == "MAN") s.drafts else ps.fold(s.drafts, (acc, p) => acc.set(p, draftEntry(np.get(p))))
    val gate = { moves: destinations.map(dst => (dst, moves.get(dst))), vers: PAGES.mapBy(p => if (ps.contains(p)) v.get(p) else NONE), open: ps }
    val obl = gateObligations(gate)
    val stale = ps.exists(p => not(plan.keys().contains(p)) or opCur(s, p) != plan.get(p))
    // C3: absent primary bytes alone do not prove that a page's name slot is free.
    val claimedCreates = ps.filter(p => plan.get(p) == ABSENT and eff.get(p) != ABSENT and s.claimed.contains(p))
    all { s.alive, canDraft(s), ps != Set(), opFree(ps), opHeld(ps), not(touches(s, ps)),
      ps.forall(p => opClean(s, p) or MUTANT == "MAC"),
      not(stale) or MUTANT == "MEX",
      claimedCreates == Set() or MUTANT == "MNS",
      (destinations.intersect(origins) == Set() and origins.size() == destinations.size()) or MUTANT == "MOverlapMoves",
      destinations.forall(dst => ps.contains(dst) and eff.get(dst) != ABSENT),
      origins.forall(src => ps.contains(src) and eff.get(src) == ABSENT and plan.get(src) != ABSENT),
      val after = install({ ...s, pages: pages, drafts: drafted }, moves, ps)
      commit({ ...after, gates: if (mv and MUTANT != "MAM") s.gates.append(gate) else s.gates },
        { ...g, vc: g.vc + PAGES.size(), mine: ps.filter(p => opClean(s, p)),
          // G: each page's text was computed from the bytes the feature expected (MEX: not the bytes it replaces).
          opRead: PAGES.mapBy(p => if (ps.contains(p)) g.opRead.get(p).union(Set(plan.get(p))) else g.opRead.get(p)),
          obl: if (mv) g.obl.union(obl) else g.obl,
          renamed: unrename(g.renamed, ps).union(destinations.filter(dst => s.disk.get(moves.get(dst)) != ABSENT)
            .map(dst => (moves.get(dst), dst))),
          wrote: ps.fold(g.wrote, (acc, p) => acc.set(p, acc.get(p).union(Set((eff.get(p), v.get(p)))))),
          promise: ended(ps.fold(g.promise, (acc, p) => acc.set(p, ack(acc.get(p), eff.get(p), v.get(p), false, 0))), drafted, after.drafts),
          bad: g.bad.union(if (ps.forall(p => opClean(s, p))) Set() else Set("D4-unclean-page-changed"))
                    .union(if (stale) Set("op-stale-base") else Set())
                    .union(if (claimedCreates != Set()) Set("name-slot-create-over-claim") else Set()) },
        "opApply") } }

  // The save of "no file": s2's guarded save (flush) with the delete as its file step (rename above).
  // s3.2: as flush, it waits while gated (MDF: the deletion ignores its gate).
  action flushDel(p: int): bool = { val pg = s.pages.get(p)
    all { s.alive, not(s.job.on), pg.held, not(pg.conflict), pg.buf == ABSENT, dirty(pg), MUTANT == "MDF" or not(gated(s, p)),
      commit({ ...s, job: { on: true, p: p, bytes: pg.buf, base: pg.base, ver: pg.ver, phase: 1, ep: 0 } },
        { ...g, orderOk: g.orderOk and not(g.obl.exists(o => o._1 == p)) }, "flush") } }

  // ================================================================ environment
  pure def window(sys: Sys, p: int): bool =     // R1: between the guard check and the rename
    sys.job.on and sys.job.phase == 2 and sys.job.p == p
  // Another program writes the path. dur: its write is already durable; otherwise a power cut may revert it
  // (Astra 2026-10-08: an honest editor or sync tool need not fsync), and Tine cannot tell which.
  action extWriteD(p: int, v: int, dur: bool): bool = all { v != s.disk.get(p), not(window(s, p)) or RACES.contains("R1"),
    commit({ ...s, disk: s.disk.set(p, v), stable: if (dur) s.stable.set(p, v) else s.stable },
      { ...g, ext: g.ext.set(p, g.ext.get(p) + 1), renamed: unrename(g.renamed, Set(p)) }, "extWrite") }
  action extWrite(p: int, v: int): bool = extWriteD(p, v, true)

  // A separate path arrives or leaves; durable external delivery, unrelated to the primary path's bytes.
  // It can happen while Tine is down. No primary-path epoch/promise is changed by this delivery.
  action extClaim(p: int, present: bool): bool = all { s.claimed.contains(p) != present,
    commit({ ...s, claimed: if (present) s.claimed.union(Set(p)) else s.claimed.exclude(Set(p)) }, g, "extClaim") }

  action crash = all { s.alive, RACES.contains("crash"), commit(down(s), gDown(g), "crash") }

  // The window reloads (webview crash, reload) while the backend runs on. Its unsent input is lost (never
  // acknowledged); requests it sent are still taken, and their answers go to nobody. MDQ: they are dropped.
  action windowCrash = all { s.alive, RACES.contains("crash"),
    val q = if (MUTANT == "MDQ") List() else s.up.foldl(List(), (acc, u) => acc.append({ ...u, cur: false }))
    commit({ ...s, w: PAGES.mapBy(_ => NOW), mb: PAGES.mapBy(_ => NOMAIL), up: q }, g, "windowCrash") }

  // Power cut: every path holds its old (stable) or its new bytes; memory is lost. On a weak filesystem an
  // acknowledged save may revert (R3): such a promise ends if no draft holds its text.
  action power(keep0: bool, keep1: bool): bool = powerK(PAGES.filter(p => (p == 0 and keep0) or (p == 1 and keep1)))
  action powerK(keep: Set[int]): bool = all { RACES.contains("power"),
    val nd = PAGES.mapBy(p => if (keep.contains(p)) s.disk.get(p) else s.stable.get(p))
    val np = PAGES.mapBy(p => {
      val pr = g.promise.get(p)
      val kept = Set(nd.get(p), s.drafts.get(p).bytes).contains(pr.bytes)
      if (RACES.contains("weak") and pr.on and pr.saved and not(kept)) endPromise(pr, pr.ver) else pr })
    // s3: a delete's move to the trash is one rename: it survives exactly when its path keeps its new state.
    val nt = PAGES.mapBy(p => if (keep.contains(p)) s.trash.get(p) else s.trashStable.get(p))
    // A delete the power cut reverted (not durable, path not kept) no longer removed anything: its bytes are back
    // at the path if they were ever durable there, or lost with another program's unflushed write (accepted).
    val nr = PAGES.mapBy(p => if (keep.contains(p)) g.removed.get(p) else g.delDurable.get(p))
    val later = PAGES.filter(p => if (keep.contains(p)) s.later.contains(p) else s.laterStable.contains(p))
    commit({ ...down(s), disk: nd, stable: nd, trash: nt, trashStable: nt, later: later, laterStable: later },
      { ...gDown(g), promise: np, removed: nr, delDurable: PAGES.mapBy(p => g.delDurable.get(p).intersect(nr.get(p))) }, "power") }

  // Launch (also returning to the graph): every draft becomes its page's buffer, at risk, before anything
  // else touches the page. A restored buffer keeps its record's version. Text typed on an older version is restored with its
  // unknown base (MRB: rebased onto the disk), so it is never saved until resolved or discarded. So is a draft whose
  // page file holds the draft's base but was written after it: that text was saved again later (MLR: ignored). A file
  // that is gone has no date.
  // So is a text recorded over itself, one of a save that was not confirmed: the file may be the one from before it,
  // back after a power cut (MUnconfirmedOver: it is given up for that file).
  // So is the text of a page that has no file: it was never written, or deleted elsewhere since, and a start cannot
  // tell (MNewPageSaves: it is saved without a question).
  pure def recoveredBase(sys: Sys, p: int, d: Draft, unread: Set[int]): int =
    if (MUTANT == "MRB" and d.base == UNKNOWN) sys.disk.get(p)
    else if (d.base == d.bytes and d.bytes != ABSENT and MUTANT != "MUnconfirmedOver")
      (if (unread.contains(p) or sys.disk.get(p) != d.bytes) UNKNOWN else d.base)
    else if (sys.later.contains(p) and sys.disk.get(p) != ABSENT and MUTANT != "MLR"
      and (unread.contains(p) or (sys.disk.get(p) == d.base and d.bytes != d.base))) UNKNOWN
    else d.base
  pure def unchanged(sys: Sys, p: int, d: Draft, unread: Set[int]): bool =
    unread.contains(p) or recoveredBase(sys, p, d, unread) == sys.disk.get(p)
  // The one question a start asks of a new page: does its file hold its text, or is its place as it was?
  pure def mayWrite(sys: Sys, p: int, d: Draft, unread: Set[int]): bool =
    d.bytes != ABSENT and (sys.disk.get(p) == d.bytes or unchanged(sys, p, d, unread))
  // An operation made p, and no old page depends on it: p is asked for itself, not with the rest.
  pure def made(sys: Sys, p: int): bool = sys.ops.foldl(false, (found, op) => found
    or (makesPage(op.records.get(p)) and not(op.moves.exists(m => m._1 == p))))

  // ---------------------------------------------------------------- a cut-off operation at the start
  // A start asks each recorded rename or merge one question, before anything touches a page: does every new page's
  // file hold its text, or is its place as the operation found it? A place that cannot be read now (unread) counts
  // as that; the guarded save finds out. It writes, moves and removes no page.
  // Yes: the operation is running again, in the one order there is (gates), with its record as it is. What another
  // program changed meanwhile is met by that order, as while Tine runs; every other page is ordinary unsaved text.
  // No: it is over. Old pages and links stand, and a new page's text is dropped only while its old page still has its
  // text (keeps; else it is that page's unsaved text). Then its record goes.
  pure def goes(sys: Sys, op: Op, unread: Set[int]): bool = {
    pure def may(m: (int, int)): bool = mayWrite(sys, m._1, sys.drafts.get(m._1), unread)
    if (MUTANT == "MSettleAny") op.moves.exists(m => may(m)) else op.moves.forall(m => may(m)) }
  pure def versions(op: Op): int -> int = PAGES.mapBy(p => if (member(op, p)) op.records.get(p).ver else NONE)
  // The pages whose newest record has nothing more to do, over the pages as their newest records hold them: of an
  // operation that goes on, those whose file has the text already.
  // MKeepsNew: the old file is compared with the new page's text. MStartSkips: a page changed meanwhile keeps its change.
  pure def answered(sys: Sys, op: Op, unread: Set[int]): Set[int] = {
    val go = goes(sys, op, unread)
    val news = op.moves.map(m => m._1)
    val olds = op.moves.map(m => m._2)
    val dropped = op.moves.filter(m => MUTANT == "MSettleDrop" or (asMade(sys, versions(op), m._1) and not(unread.contains(m._2))
      and (if (MUTANT == "MKeepsNew") sys.disk.get(m._2) == sys.pages.get(m._1).buf else keeps(sys, versions(op), m._2)))).map(m => m._1)
    val rest = PAGES.filter(p => asMade(sys, versions(op), p) and not(news.contains(p)) and not(makesPage(op.records.get(p)))
      and ((not(unread.contains(p)) and sys.disk.get(p) == op.records.get(p).bytes)
        or (MUTANT == "MStartSkips" and not(unchanged(sys, p, op.records.get(p), unread)))
        or (not(go) and MUTANT != (if (olds.contains(p)) "MSettleForgetsOld" else "MSettleLinks"))))
    if (op.moves == Set()) Set() else if (go) rest else rest.union(dropped) }
  // The order of an operation that goes on: a page that is done, or was typed on under its old name, holds nothing up.
  pure def resumed(sys: Sys, op: Op): Gate =
    { moves: op.moves, vers: versions(op),
      open: PAGES.filter(p => member(op, p) and sys.pages.get(p).held
        and not(op.moves.exists(m => m._2 == p) and sys.pages.get(p).buf != ABSENT)) }

  pure def gateObligations(gt: Gate): Set[(int, int, int, int)] =
    gt.moves.fold(Set(), (obl, move) => {
      val dst = move._1
      val src = move._2
      val afterDst = if (gt.open.contains(dst)) gt.open.exclude(receivers(gt)).map(p => (p, dst, gt.vers.get(dst), dst)) else Set()
      val afterRef = if (gt.open.contains(src)) gt.open.exclude(receivers(gt).union(sources(gt)))
        .map(p => (src, p, gt.vers.get(p), dst)) else Set()
      obl.union(afterDst).union(afterRef)
    })
  action launchUnread(claim: bool, unread: Set[int]): bool = all { not(s.alive),
    val owners = if (claim and (s.owners == Set() or MUTANT == "MDoubleOwner")) s.owners.union(Set(0)) else s.owners
    val going = filterOps(s.ops, op => op.moves != Set() and goes(s, op, unread))
    val news = going.foldl(Set(), (acc, op) => acc.union(op.moves.map(m => m._1)))
    val held = PAGES.mapBy(p => { val d = s.drafts.get(p)
      if (d.bytes == NONE) NOPAGE
      else { ...NOPAGE, held: true, buf: d.bytes, base: d.base, obs: NONE, ver: d.ver, risk: true, typed: true } })
    val done = s.ops.foldl(Set(), (acc, op) => acc.union(answered({ ...s, pages: held }, op, unread)))
    // A restored page keeps its record's version: no record is written anew. A text whose page has no file is the
    // user's, unless an operation is still to make that page.
    val pages = PAGES.mapBy(p => {
      val d = s.drafts.get(p)
      val saved = news.contains(p)
        or (made(s, p) and (mayWrite(s, p, d, unread) or MUTANT == "MMadeBlind") and MUTANT != "MMadeWaits")
      if (done.contains(p)) NOPAGE
      // Its place is as the operation found it, or its save finds out.
      else if (saved) held.get(p)
      else if (makesPage(d) and MUTANT != "MNewPageSaves") { ...held.get(p), base: UNKNOWN }
      else { ...held.get(p), base: if (held.get(p).held) recoveredBase(s, p, d, unread) else ABSENT } })
    val up = { ...s, alive: true, owners: owners, pages: pages }
    // MNotBusy: the operation goes on, but nothing says so.
    val gates = if (MUTANT == "MNotBusy") List() else going.foldl(List(), (acc, op) => acc.append(resumed(up, op)))
    val sys = going.foldl({ ...up, gates: gates }, (acc, op) => { ...acc, carried: carries1(acc, op) })
    // An operation that stops is no rename any more: what else it makes, it still writes.
    def stops(op: Op): bool = op.moves != Set() and not(goes(s, op, unread))
    val over = s.ops.foldl(Set(), (acc, op) => if (stops(op) or (op.moves == Set() and MUTANT == "MMadeOnce")) acc.union(Set(op.records)) else acc)
    val tidied = if (not(canDraft(sys))) sys
      else absorb({ ...sys, ops: sys.ops.foldl(List(), (acc, op) => acc.append(if (stops(op)) { ...op, moves: Set() } else op)) },
        op => over.contains(op.records))
    // A new page that is dropped leaves its text on its old page: from now on it is that page's promise.
    val stopped = filterOps(s.ops, op => stops(op))
    val moved = stopped.foldl(Set(), (acc, op) => acc.union(op.moves)).filter(m => done.contains(m._1))
    val lost = stopped.foldl(false, (found, op) => found or op.moves.exists(m => done.contains(m._1)
      and (not(newest(s, op, m._1)) or s.disk.get(m._2) == ABSENT or s.disk.get(m._2) != op.records.get(m._2).base)))
    val promise = PAGES.mapBy(p => {
      val pr = g.promise.get(p)
      // What a weak disk lost again after a save (R3), and nothing saves once more, is no promise either.
      if (done.contains(p) and (not(pr.saved) or (RACES.contains("weak") and s.disk.get(p) != pr.bytes))) endPromise(pr, pr.ver) else pr })
    commit(tidied, { ...g,
      promise: moved.fold(promise, (acc, m) => {
        val text = s.disk.get(m._2)
        if (s.stable.get(m._2) != text) acc
        else acc.set(m._1, endPromise(acc.get(m._1), acc.get(m._1).ver))
          .set(m._2, { on: true, bytes: text, ver: g.vc, saved: true, ep: g.ext.get(m._2) }) }),
      obl: going.foldl(Set(), (acc, op) => acc.union(gateObligations(resumed(up, op)))),
      renamed: going.foldl(Set(), (acc, op) => acc.union(op.moves.map(m => (m._2, m._1))
        .filter(r => s.disk.get(r._1) != ABSENT and pages.get(r._1).held and pages.get(r._1).buf == ABSENT))),
      bad: if (lost) g.bad.union(Set("start-dropped-text")) else g.bad }, "launch") }
  action launchWithClaim(claim: bool): bool = launchUnread(claim, Set())
  action launch = launchWithClaim(true)

  // The existing owner lock serializes the device-local draft namespace.
  action otherOwner(claim: bool): bool = all {
    if (claim) s.owners == Set() else s.owners.contains(1),
    commit({ ...s, owners: if (claim) Set(1) else s.owners.exclude(Set(1)) }, g, "owner") }
  action draftStore(ok: bool): bool = all { s.alive, s.owners.contains(0), s.draftOK != ok,
    commit({ ...s, draftOK: ok }, g, "draftStore") }

  // ================================================================ the next-state relation
  pure val BOOLS = Set(true, false)
  action step = any {
    nondet p = PAGES.oneOf() any { wOpen(p), wSend(p), wDiscard(p), wClose(p), wRecv(p), flush(p), observe(p), draftSync(p), recordFirst(p) },
    nondet p = PAGES.oneOf() nondet v = TEXTS.oneOf() any { wEdit(p, v), wResolve(p, v) },
    nondet p = PAGES.oneOf() nondet q = PAGES.oneOf() nondet dS = TEXTS.oneOf() nondet dD = TEXTS.oneOf() wOpTo(p, q, dS, dD),
    check, rename, saveFail, switchReq, switchFin, crash, windowCrash,
    launch,
    nondet ok = BOOLS.oneOf() any { dirSync(ok), deliverUp(ok) },
    nondet p = PAGES.oneOf() nondet v = TEXTS.union(Set(ABSENT)).oneOf() nondet dur = BOOLS.oneOf() extWriteD(p, v, dur),
    nondet keep = PAGES.powerset().oneOf() powerK(keep),
    // s3.4: a name claimant on another path can arrive between planning and admission.
    nondet p = PAGES.oneOf() nondet present = BOOLS.oneOf() extClaim(p, present),
    // s3
    nondet p = PAGES.oneOf() any { opDelete(p), flushDel(p), load(p) },
    nondet src = PAGES.oneOf() nondet dst = PAGES.oneOf() nondet refs = PAGES.exclude(Set(src, dst)).powerset().oneOf()
      nondet rt = refs.setOfMaps(TEXTS).oneOf() opRename(src, dst, refs, rt),
    // s3.3: the feature planned on the bytes the pages hold now (a stale plan is refused, not a step)
    nondet ps = PAGES.powerset().exclude(Set(Set())).oneOf() nondet eff = ps.setOfMaps(TEXTS.union(Set(ABSENT))).oneOf()
      nondet dst = PAGES.union(Set(NONE)).oneOf() nondet src = PAGES.oneOf()
      opApply(eff, PAGES.mapBy(p => opCur(s, p)), dst, if (dst == NONE) NONE else src),
    nondet dst = PAGES.oneOf() nondet dst2 = PAGES.oneOf() nondet src = PAGES.oneOf() nondet src2 = PAGES.oneOf()
      nondet ps = PAGES.powerset().oneOf() nondet eff = ps.setOfMaps(TEXTS.union(Set(ABSENT))).oneOf()
      all { dst != dst2, opApplyMoves(eff, PAGES.mapBy(p => opCur(s, p)), Map(dst -> src, dst2 -> src2)) },
  }

  // Renames and starts far more often than `step` picks them, with places a start cannot read and failing writes.
  action settleStep = any {
    step,
    nondet p = PAGES.oneOf() load(p),
    nondet src = PAGES.oneOf() nondet dst = PAGES.oneOf() nondet refs = PAGES.exclude(Set(src, dst)).powerset().oneOf()
      opRename(src, dst, refs, refs.mapBy(_ => 3)),
    nondet src = PAGES.oneOf() nondet dst = PAGES.oneOf() nondet v = TEXTS.oneOf()
      all { src != dst, opApply(Map(src -> ABSENT, dst -> v), Map(src -> opCur(s, src), dst -> opCur(s, dst)), dst, src) },
    check, rename, dirSync(true), crash,
    nondet p = PAGES.oneOf() any { flush(p), flushDel(p), draftSync(p) },
    saveFail,
    nondet unread = PAGES.powerset().oneOf() launchUnread(true, unread),
    nondet ok = BOOLS.oneOf() draftStore(ok),
  }

  // ================================================================ THE GUARANTEE
  // A. No loss. Tine promises, per page, the newest text it has acknowledged: by a Published save (dated at
  //    its guarded rename), a durable draft, an applied move (its receiving page's new text), or any other
  //    non-user step that shows a page as saved (see commit). After any crash, power cut or graph switch,
  //    each promised text, or a newer text of that page that Tine wrote, is at its path or in the draft store.
  //    A promise ends only when: another program writes the path after Tine's own guarded rename put the
  //    promised bytes there (Q12); the user discards the page and the bytes shown differ; a weak-filesystem
  //    power cut (R3).
  //    Moves: with the receiver's text promised from the moment the move is applied, a move that removes text
  //    from one page can lose it only by losing that promise.
  def copies(p: int): Set[int] = Set(s.disk.get(p), s.drafts.get(p).bytes)
  val noLoss: bool = s.alive or PAGES.forall(p => {
    val pr = g.promise.get(p)
    not(pr.on) or (pr.saved and g.ext.get(p) > pr.ep) or
    copies(p).exists(c => c == pr.bytes or g.wrote.get(p).exists(w => w._1 == c and w._2 > pr.ver)) })

  // B. Unsaved is never replaced. Outside user actions, crash and power cut, a backend step that replaces or
  //    drops a buffer finds its text acknowledged, or holding no unpublished input and equal to the newest
  //    disk read. Closing the graph additionally accepts a buffer whose text is in the draft store.
  //    A user request may replace only the pages it names; a submit typed on an older version is not a user
  //    action here: it may only replace a buffer that is safe, whose bytes the user was shown (as G: the
  //    typing was done on top of them), or that holds no user input at all (only file bytes, which A and G
  //    govern; ind5: file bytes the user was never shown that a later external write already replaced).
  //    (Checked by each step in commit: a is the page before the step, b after, pr the promise after.)
  def keptB(p: int, nsys: Sys, np: int -> Promise, mine: Set[int], name: str): bool = {
    val a = s.pages.get(p)
    val b = nsys.pages.get(p)
    val replaced = a.held and (not(b.held) or b.buf != a.buf)
    val pr = np.get(p)
    val safe = (not(a.typed) and a.buf == a.obs) or (pr.ver >= a.ver and pr.bytes == a.buf)
    val shown = (name == "uStale" or name == "uOpStale") and (g.seen.get(p).contains(a.buf) or not(a.typed))
    not(replaced) or mine.contains(p) or name == "crash" or name == "power"
      or safe or shown or (name == "switchFin" and nsys.drafts.get(p).bytes == a.buf) }

  // B'. What the window sent is taken by the backend. (1) The window's text is replaced only once the
  //    backend has it: no unsent input, and no request on its way except the one being answered. (2) A
  //    submitted text becomes the page's buffer (checked by the request steps). (3) Until then it is in the
  //    backend's request queue, a window reload included (accepted). A window reload loses unsent input
  //    (never acknowledged). An answer replaces the window's text only once the backend has taken that text.
  pure val WUSER = Set("wEdit", "wResolve", "wOp", "windowCrash", "crash", "power")
  def keptW(p: int, nsys: Sys, owed: Set[(int, int)], name: str): bool = {
    val a = s.w.get(p)
    val b = nsys.w.get(p)
    val replaced = a.on and (not(b.on) or b.text != a.text)
    not(replaced) or WUSER.contains(name) or (not(a.pend) and (not(a.sent) or (name == "wAck" and not(owed.contains((p, a.text)))))) }
  val accepted: bool = not(s.alive) or g.owed.forall(o => s.up.foldl(false, (acc, u) => acc or carries(u).contains(o)))

  // C. A Tine write never replaces bytes other than those its guard check found (R1: another program may
  //    write between the check and the rename).
  // G. A Tine save never replaces file bytes the user was never shown, unless Tine wrote them itself; across
  //    crashes too. So text typed on a version the backend had moved past is never saved over the change it
  //    missed until the user has seen it (resolve) or dropped the text (discard). Bytes are compared as bytes,
  //    like the guard: content changed back to bytes the user has seen counts as seen. (C, G, B, B'(2) are
  //    recorded in g.bad.)
  val transitions: bool = g.bad == Set()

  // D (s3). Bytes a Tine delete removed from a path are at that path or in the trash, across power cuts too.
  val trashed: bool = PAGES.forall(p => g.removed.get(p).forall(b => s.trash.get(p).contains(b) or s.disk.get(p) == b))

  val guarantee: bool = noLoss and transitions and accepted and trashed

  // s3.2 (Martin 2026-10-10, option 2), checked beside the guarantee, which they do not widen.
  // Order: while the backend runs, no save of a page starts before every page its rename's order puts first has
  //    published the operation's version or a later one, unless a Discard cancelled that dependency.
  val orderHolds: bool = g.orderOk and s.owners.size() <= 1
  // Resolves: while the backend runs, a renamed page keeps a file at its source or its destination (until another
  //    program or a later operation changes either). Cleared by down: across a crash, power cut or switch only A holds.
  val renameResolves: bool = g.renamed.forall(r => s.disk.get(r._1) != ABSENT or s.disk.get(r._2) != ABSENT)
  val draftOwner: bool = s.owners.size() <= 1
  // Each page of an operation that still owes a save has a record, whatever happened to it since.
  val retainedRecords: bool = s.ops.foldl(true, (kept, op) => kept and
    (not(owes(s, op)) or PAGES.forall(p => not(member(op, p)) or s.drafts.get(p).bytes != NONE)))
  // Nothing of a rename or merge is left.
  val noMoves: bool = s.ops.foldl(true, (none, op) => none and op.moves == Set())
  // A page belongs to one operation's record.
  val oneRecord: bool = PAGES.forall(p => s.ops.foldl(0, (n, op) => if (member(op, p)) n + 1 else n) <= 1)
  val disjointMoves: bool = s.ops.foldl(true, (valid, op) => valid and op.moves.forall(a => op.moves.forall(b =>
    a == b or Set(a._1, a._2).intersect(Set(b._1, b._2)) == Set())))

  // ---------------------------------------------------------------- TLC: bound and reachability witnesses
  val within: bool = g.vc <= VMAX and PAGES.forall(p => g.ext.get(p) <= EMAX) and s.up.length() <= QMAX
  // Each witness is FALSE once the run reaches the named behaviour.
  val wMove: bool = not(PAGES.exists(p => s.drafts.get(p).bytes != NONE and s.pages.get(p).held and PAGES.exists(q => q != p and s.pages.get(q).typed)))
  val wStale: bool = not(PAGES.exists(p => s.pages.get(p).base == UNKNOWN))
  val wStaleRestored: bool = not(s.alive and PAGES.exists(p => s.pages.get(p).base == UNKNOWN and s.pages.get(p).obs == NONE))
  val wCrashDuplicate: bool = not(not(s.alive) and PAGES.exists(p => s.drafts.get(p).bytes == 3 and PAGES.exists(q => q != p and s.disk.get(q) == 1)))
  val wWindowCrashQueued: bool = not(s.up.foldl(false, (acc, u) => acc or not(u.cur)))
  val wOpenFail: bool = not(PAGES.exists(p => s.mb.get(p).on and s.mb.get(p).ack >= 0 and not(s.mb.get(p).held)))
  val wHeldDiscard: bool = not(PAGES.exists(p => s.pages.get(p).held and s.pages.get(p).risk and not(s.pages.get(p).typed) and s.pages.get(p).buf == s.pages.get(p).base and s.pages.get(p).obs != NONE))
  // @@SCENARIOS@@
}

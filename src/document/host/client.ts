// The window client of the page host (STEP3-DESIGN §4; plan v3 §5; REVIEW-3b-plan2
// S4/S5/S7/R7). One instance per graph binding. It transcribes the model's window
// (`storage-s3.qnt` wOpen/wEdit/wSend/wResolve/wDiscard/wOpTo/wClose/wRecv) over a
// page-host port and a document port. It holds no disk base revisions, save
// retries, drafts or conflict detection of its own (§4.3): those are the host's.
// It does keep the window's authoring baseline and version (`installed`, the
// Open's `baseline`) and waits, with a pause between asks, until the host has
// published what it took (J6 `needed`/`waited`).
//
// Wired by `wiring.ts` (step 3b P2b): the only page persistence of the window.

import type { AliasOpenRefusal } from "../../interface";
import type { ClipboardSourcePage } from "../clipboardSlot";
import type { EditKinds } from "../../editKind";
import type { DiskToken, EditKind, OwedPage, PageRefusal, PublishedNeed, PublishedWait, UnsavedPage } from "../../interface/ipc.gen";
import type { GraphChange } from "../../graphAnswers";
import type { Format, PageDto, PageKind } from "../../types";
import { cutSourceMatches } from "../cutSource";
import { inFileFormat, type Fold } from "../convert";
import type { ExternalChangeUi } from "../external";
import { STALE_VERSION, type HostPort } from "./protocol";
import { Unproved } from "./unproved";
import type { MailNotice, MailPage, PageMail } from "../../interface/ipc.gen";

/** What the installed text's bytes were: a file revision, a proved absence, or unknown. */
export type BaselineRev = { kind: "file"; rev: string } | { kind: "no-file" } | { kind: "unknown" };

/** The document's facts about a loaded page instance, as installed. `rev` names
 * the bytes the installed text came from (a loader read or host content). */
export interface PageFacts {
  instance: number;
  path: string | null;
  proposalDay?: number;
  kind: PageKind;
  format: Format;
  rev: BaselineRev;
  /** The host text the page's text was typed on: what was last installed, loaded or taken. */
  text: PageDto;
}

const OWN = Symbol();
export type Content = { kind: "page"; dto: PageDto; own?: typeof OWN } | { kind: "no-file" };

/** Single per-page pending delivery owned by `HostClient`: either host content
 * withheld by a hold / "always ask" (`mail`) or a deferred watcher/read change
 * (`reread` / `removed`) awaiting a replaceable page. */
export type PendingDelivery =
  | { kind: "mail"; content: Content; version: number; asks: boolean }
  | { kind: "reread" | "removed"; change: GraphChange; own: boolean; ui?: ExternalChangeUi };

/** The document side (P2b wires it to `workingSet`/`convert`). */
export interface DocumentPort {
  facts(name: string): PageFacts | null;
  /** The page's current text as a DTO, captured synchronously at send, with the
   * root that projection folded into its pre-block (`projectPage`). */
  project(name: string): { dto: PageDto; fold: Fold | null } | null;
  /** Replace the page's text (host content, or a move's planned text). */
  install(name: string, content: Content): void;
  /** Content holds outside the client: a block move in flight or a component
   * draft (`textPinned`, the pin part of `reloadDisposition`'s "skip"). */
  holds(name: string): boolean;
  /** "Always ask": the host's disk text `content` waits in the external-change
   * bar instead of replacing the page's shown text (`alwaysAskHolds`). */
  holdsPush(name: string, content: Content): boolean;
  /** The page was deleted in this window (delete tombstone). */
  tombstoned(name: string): boolean;
  /** Retire read applicability when the host takes this instance's text. */
  took(name: string): void;
  /** The page's text is in its file, at `rev`. */
  published(name: string, rev: string | null): void;
  /** What is typed on the page from now on is typed on `text` (`PageFacts.text`). */
  typedOn(name: string, text: PageDto): void;
  /** Retire read applicability when the host releases this window's page. */
  released(name: string): void;
}

export interface AssetWrites {
  pending(): readonly Promise<unknown>[];
  started(): number;
}

type Request = "open" | "submit" | "move" | "discard" | "close";
/** The text a request hands over, whether it was `behind` (sent with the text it
 * was typed on), and the kinds of the typing it sends again when it proves to be. */
interface SentText { dto: PageDto; behind?: boolean; kinds?: readonly EditKind[] }
type Phase =
  | { kind: "idle" }
  | { kind: "sending" | "inFlight"; id: number; request: Request; editSeq: number; instance: number | null; clock: number; text?: SentText };

type Refusal = PageRefusal | AliasOpenRefusal | string;

export interface Answered { took: boolean; refusal: Refusal | null }

/** Whether Tine's own save wrote a version of a page whose sent text held given
 * blocks (`HostClient.watchBlocks`). `proved` turns true once and stays. */
export interface BlockWatch { readonly proved: boolean; release(): void }

interface Watch {
  ids: readonly string[];
  /** The page's outstanding text request, and whether the DTO it sent held every id. */
  sent: { id: number; holds: boolean } | null;
  /** The newest version the host took, or joined with another program's text, when its DTO held every id; else null. */
  held: number | null;
  proved: boolean;
  /** Released: forgotten at the page's next send. */
  dead: boolean;
}

/** The blocks a sent text holds: every id of its outline, plus the root its
 * producer folded into the pre-block when the pre-block still begins with the
 * fold's text as whole lines, where the projection put it (a reviewed union can
 * rewrite it; an equal line further down is someone else's). The text as sent,
 * never the window's document, and never an earlier send's fold.
 * O(blocks + fold text). */
function heldIds(dto: PageDto, fold: Fold | null): Set<string> {
  const ids = new Set<string>();
  const pending = [...dto.blocks];
  while (pending.length) {
    const block = pending.pop()!;
    ids.add(block.id);
    pending.push(...block.children);
  }
  const text = fold?.text.replace(/\n+$/, "");
  const pre = dto.pre_block ?? "";
  if (fold && text && (pre === text || pre.startsWith(`${text}\n`))) ids.add(fold.id);
  return ids;
}

/** Whether host text is what "always ask" asks about: the host's last disk
 * observation (equal revisions, or no file), clean and not at risk. Other
 * text (another window's input, a conflicted buffer, a recovered draft)
 * installs or waits as with the setting off. */
function asksAlways(mail: MailPage): boolean {
  if (mail.conflict || mail.risk) return false;
  const disk = mail.disk;
  return mail.text.kind === "no-file" ? disk?.kind === "no-file"
    : mail.text.kind === "page" && disk?.kind === "file" && mail.text.dto.rev === disk.rev;
}

interface Acquisition {
  pin: boolean | "editor";
  commit?: () => Promise<boolean> | boolean;
  /** The page that holds it. `rebind` moves it onto the reopened page, so a
   * release made before the rebind still frees what it acquired. */
  page: Page;
}

interface Page {
  name: string;
  key: string | null;
  path: string | null;
  /** The host holds the page for this window (model `on`). */
  on: boolean;
  /** The host version the window's text is authored on (model `bv`); null: the
   * page has gone on, so its input is sent with the text it was typed on. */
  version: number | null;
  editSeq: number;
  sentSeq: number;
  phase: Phase;
  /** Mail that arrived while a request was still `sending` (F1), replayed at admission. */
  stash: PageMail[];
  /** The authoring baseline an Open compares (S5): fixed when the Open is sent. */
  baseline: (PageFacts & { version: number | null; entry: boolean }) | null;
  observed: { disk: DiskToken | null; conflict: boolean; held: boolean; unremoved: boolean } | null;
  notice: MailNotice | null;
  /** Single pending delivery slot for this page: withheld host content (`mail`)
   * or a deferred watcher/read change (`reread` / `removed`). */
  delivery: PendingDelivery | null;
  /** Load-retry waiters waiting for this page to become replaceable (`onHostPageReady`). */
  readyWaiters: Map<string, () => void>;
  /** The latest version the host took from this window or held unsaved at its Open: what must publish (S1). */
  needed: number | null;
  /** The highest taken version a publication wait answered true for (J6). */
  waited: number | null;
  /** The taken version a publication wait is running for (J6). */
  waiting: number | null;
  /** The pause before a publication wait is asked again after a false answer. */
  retry: ReturnType<typeof setTimeout> | null;
  /** Runs while the page stays open for its last save (`SAVED_OPEN_MS`). */
  saved: ReturnType<typeof setTimeout> | null;
  /** Another file wants its name: it stays open for no notice. */
  wanted?: boolean;
  /** The kind a page not loaded yet is created as (`createPage`). */
  hint?: PageKind;
  refusal: Refusal | null;
  refs: Set<Acquisition>;
  kinds: EditKind[];
  timer: ReturnType<typeof setTimeout> | null;
  /** When the pending debounce's burst began (its max-wait anchor). */
  burst: number | null;
  waiters: (() => void)[];
  answered: ((answer: Answered) => void)[];
  /** Live block watches (`watchBlocks`); empty except while a capture's save is unconfirmed. */
  watches: Watch[];
}

/** A cut source stamped with the host page it was cut from (R7). */
export interface HostCutSource extends ClipboardSourcePage { key: string | null; session: number }

/** A Concord review's identity, taken when the user reviewed (S7). */
export interface ReviewTicket { name: string; instance: number; session: number; editSeq: number;
  version: number | null; disk: DiskToken }

const SEND_DEBOUNCE_MS = 400;
/** A continuous burst still sends at least this often (STEP3 §13, §16-6). */
const SEND_MAX_WAIT_MS = 1000;
/** After a false publication answer no terminal notice explains (a failed call,
 * a host that ended), the window asks again this much later. */
const PUBLICATION_RETRY_MS = 1000;
/** A page stays open this long after its last save, as long as the host names
 * the words another program takes out of it (`MailNotice.taken`). */
const SAVED_OPEN_MS = 60_000;

/** A page's text and outline, without keys. */
const wordsOf = (dto: PageDto) =>
  JSON.stringify({ ...dto, pre_block: dto.pre_block?.trimEnd() || null }, ["pre_block", "blocks", "raw", "children"]);

function sameToken(a: DiskToken | null | undefined, b: DiskToken | null | undefined): boolean {
  return !!a && !!b && a.kind === b.kind && (a.kind === "no-file" || a.rev === (b as { rev: string }).rev);
}

/** Concord's reviewed disk revision as a typed token: `"absent"` is a proved
 * missing file (`NoFile`), never `File("absent")` (S7). */
export function reviewedDiskToken(conflictRev: string): DiskToken {
  return conflictRev === "absent" ? { kind: "no-file" } : { kind: "file", rev: conflictRev };
}

export class HostClient {
  session = 0;
  private nextId = 1;
  private readonly pages = new Map<string, Page>();
  private readonly byKey = new Map<string, Page>();
  /** Mail for a key no Open has named yet (an answer can beat the Open's reply). */
  private unrouted: PageMail[] = [];
  /** Mail that arrived while the session was being replaced (S8). */
  private rebinding: PageMail[] | null = null;
  /** What this client last installed or had taken on a page instance: the
   * revision and host version its text is (outlives a close; S5). */
  private readonly installed = new Map<string, { instance: number; rev: BaselineRev; version: number | null }>();
  private readonly frozen = new Set<string>();
  /** Every local edit anywhere: a change across a barrier means new work (S1). */
  editClock = 0;
  /** Typed text not yet proved in its file (the "not saved" sign's answer). */
  readonly unproved = new Unproved();
  /** Keys a proof request for `unproved` is running for. */
  private readonly asking = new Set<string>();
  /** The last host answer this client consumed (a restore's watermark, S8). */
  consumed = 0;
  /** Told after every change a view shows (an edit, a request sent, an admission, an answer, a push, a
   * drop). Every change of `busy`, `owes`, `conflicted`, `isOpen` or `holdsContent` must be told: the
   * query results gate (wiring.ts) reads them only when this moves its revision. */
  onChange: () => void = () => {};

  constructor(
    readonly host: HostPort,
    readonly doc: DocumentPort,
    readonly assets: AssetWrites,
    private readonly savedOpenMs = SAVED_OPEN_MS,
  ) {}

  /** Bind to a session (`page_window_reloaded`): request ids continue above the host's watermark. */
  async bind(): Promise<void> {
    const { session, nextId } = await this.host.windowReloaded();
    this.session = session;
    this.nextId = nextId;
    // windowReloaded retired the prior session's mail. A fresh host starts at
    // zero; a surviving host supplies its existing request floor. Neither the
    // previous client's watermark nor an unconditional zero proves that floor.
    this.consumed = Math.max(0, nextId - 1);
  }

  /** Rebind after a restore or relaunch (S8): drop every page's client state and
   * held mail, take the new session, then reopen the pages still acquired. Mail
   * that arrives meanwhile is replayed only if it carries the new session. */
  async rebind(): Promise<void> {
    const pages = [...this.pages.values()];
    const acquired = pages.filter((page) => page.refs.size).map((page) => [page.name, page.refs] as const);
    const waiting = pages.flatMap((page) => [...page.readyWaiters.values()]);
    for (const page of pages) this.drop(page);
    this.unrouted = [];
    this.installed.clear();
    this.unproved.clear();
    this.rebinding = [];
    try {
      await this.bind();
    } finally {
      const early = this.rebinding;
      this.rebinding = null;
      for (const [name, refs] of acquired) {
        if (!refs.size) continue; // every acquisition was released while binding
        const page = this.state(name);
        for (const ref of refs) { page.refs.add(ref); ref.page = page; }
        this.open(page);
      }
      for (const mail of early) this.receive(mail);
      for (const wake of waiting) wake(); // each load asks again, and waits again if its page is still held
    }
  }

  // ------------------------------------------------------------- acquisition (S5)

  /** Edit intent: a block enters editing, a component draft activates (`pin`), or
   * an operation targets the page. The first reference opens the page; the page
   * stays open until every reference is released and no input is pending. A pin
   * also holds host content back from the text (S4), and `commit` is what a
   * freeze awaits before it counts the pin's input (a failed commit fails it). */
  acquire(name: string, options: { pin?: Acquisition["pin"]; commit?: () => Promise<boolean> | boolean; at?: { path: string; day?: number } } = {}): () => void {
    const page = this.state(name);
    const ref: Acquisition = { pin: options.pin ?? false, commit: options.commit, page };
    page.refs.add(ref);
    this.open(page, options.at);
    let released = false;
    return () => {
      if (released) return;
      released = true;
      // The page object, not its name: a title rename (`rekey`) keeps it, and
      // a rebind moves the acquisition (a release during one is not carried over).
      const page = ref.page;
      if (!page.refs.delete(ref) || this.pages.get(page.name) !== page) return;
      if (ref.pin) this.reevaluate(page);
      this.maybeClose(page);
      // An unpin can install held content (holdsContent turns false) while
      // another acquisition keeps the page open, so maybeClose says nothing.
      if (ref.pin) this.onChange();
    };
  }

  /** The dirty funnel (`markDirty`/`addDirty`): every programmatic mutation. An
   * edit on a page no surface acquired opens it here (the fallback). */
  noteEdit(name: string, kinds: EditKind | EditKinds): void {
    const page = this.state(name);
    this.edited(page);
    for (const kind of typeof kinds === "string" ? [kinds] : kinds) if (!page.kinds.includes(kind)) page.kinds.push(kind);
    this.open(page);
    this.schedule(page);
    this.onChange();
  }

  /** A title-identity rename moved the loaded instance to `newName`. The host's
   * key names the file, so it stays; the client page follows the name. */
  rekey(oldName: string, newName: string): void {
    const page = this.pages.get(oldName);
    if (!page || this.pages.has(newName)) return;
    this.pages.delete(oldName);
    page.name = newName;
    this.pages.set(newName, page);
    this.unproved.rename(oldName, newName);
    if (page.delivery && page.delivery.kind !== "mail") {
      page.delivery = { ...page.delivery, change: { ...page.delivery.change, name: newName } };
    }
    const known = this.installed.get(oldName);
    this.installed.delete(oldName);
    if (known) this.installed.set(newName, known);
    if (this.frozen.delete(oldName)) this.frozen.add(newName);
    this.onChange();
  }

  // ------------------------------------------------------------- queries

  isDirty(name: string): boolean {
    const page = this.pages.get(name);
    return !!page && page.editSeq > page.sentSeq;
  }

  /** Dirty, a request outstanding, or mail not yet replayed: work the host has not answered. */
  busy(name: string): boolean {
    const page = this.pages.get(name);
    return !!page && (page.editSeq > page.sentSeq || page.phase.kind !== "idle" || page.stash.length > 0);
  }

  /** Another file wants the name `name`: a page open only to be told of another
   * program's words closes now. The host still has them for its next Open. */
  letGo(name: string): void {
    const page = this.pages.get(name);
    if (!page?.on || page.wanted) return;
    page.wanted = true;
    this.maybeClose(page);
  }

  /** Pending host content or deferred external change not yet delivered. */
  holdsContent(name: string): boolean { return !!this.pages.get(name)?.delivery; }

  /** A Close command for `name` is currently in flight. */
  isClosing(name: string): boolean {
    const phase = this.pages.get(name)?.phase;
    return phase?.kind === "sending" && phase.request === "close";
  }

  /** Record a deferred external change or removal in the page's single pending slot. */
  deferDelivery(name: string, change: GraphChange, own = false, ui?: ExternalChangeUi): void {
    if (this.retired) return;
    const page = this.state(name);
    // Newer host content waits here: it holds what this note asks to read, or the note only says why it is gone.
    if (page.delivery?.kind === "mail" && !(change.removed && page.delivery.content.kind === "no-file")) return;
    page.delivery = { kind: change.removed ? "removed" : "reread", change, own, ui: own ? ui : undefined };
    this.onChange();
  }

  /** Call `run` once `name` is replaceable; replaces an earlier wait with the same `key`. */
  onPageReady(name: string, key: string, run: () => void): () => void {
    if (this.retired) return () => {};
    const page = this.state(name);
    page.readyWaiters.set(key, run);
    return () => {
      if (page.readyWaiters.get(key) === run) page.readyWaiters.delete(key);
      this.maybeClose(page);
    };
  }

  /** Run every ready waiter and replay every pending reread/removal whose page is replaceable. */
  drainReady(ready: (name: string) => boolean, run: (change: GraphChange, own: boolean, ui?: ExternalChangeUi) => void): void {
    if (this.retired) return;
    let changed = false;
    for (const page of [...this.pages.values()]) {
      if (this.retired || this.pages.get(page.name) !== page) continue;
      const pending = page.delivery && page.delivery.kind !== "mail" ? page.delivery : null;
      if (!page.readyWaiters.size && !pending) continue;
      if (!ready(page.name)) continue;
      const waiters = [...page.readyWaiters.values()];
      page.readyWaiters.clear();
      if (pending) { page.delivery = null; changed = true; }
      this.maybeClose(page);
      for (const wake of waiters) { if (this.retired) return; wake(); }
      if (pending && !this.retired) run(pending.change, pending.own, pending.ui);
    }
    if (changed && !this.retired) this.onChange();
  }

  conflicted(name: string): boolean {
    return !!this.pages.get(name)?.observed?.conflict;
  }

  /** The conflict is over a deleted page whose file is still there. */
  unremoved(name: string): boolean {
    return !!this.pages.get(name)?.observed?.unremoved;
  }

  /** Which two texts the host last found to differ, for a page in conflict: the
   * version of its input and the file. Null without a conflict or a file, and
   * for a deleted page's file: its text is not another version of the input. */
  comparison(name: string): string | null {
    const page = this.pages.get(name);
    if (!page?.observed?.conflict || page.observed.unremoved) return null;
    const { disk } = page.observed;
    return disk?.kind === "no-file" ? null : `${page.version}:${disk?.rev}`;
  }

  /** Publication debt (J6; REVIEW-3b-P2b B1/R1): a version the host took from
   * this window, or held unsaved when the page opened, that no true publication
   * answer has discharged. Every path that lets go of a loaded page consults it
   * (guard: publicationDebt.guard.test.ts). */
  owes(name: string): boolean {
    const page = this.pages.get(name);
    return !!page && this.owing(page);
  }

  /** The disk state the host last observed for the page (what Keep mine resolves against). */
  disk(name: string): DiskToken | null {
    return this.pages.get(name)?.observed?.disk ?? null;
  }

  /** The host's save and draft status for the page. */
  notice(name: string): MailNotice | null {
    return this.pages.get(name)?.notice ?? null;
  }

  /** Why the page's last command or request was refused, if it was. */
  refusal(name: string): Refusal | null {
    return this.pages.get(name)?.refusal ?? null;
  }

  keyOf(name: string): string | null {
    return this.pages.get(name)?.key ?? null;
  }

  pathOf(name: string): string | null {
    return this.pages.get(name)?.path ?? null;
  }

  pathOfKey(key: string): string | null {
    return this.byKey.get(key)?.path ?? null;
  }

  isOpen(name: string): boolean {
    return !!this.pages.get(name)?.on;
  }

  isFrozen(name: string): boolean {
    return this.frozen.has(name);
  }

  names(): string[] {
    return [...this.pages.keys()];
  }

  /** Each scoped page's edit sequence, for the barrier's work identity (S1). */
  editSeqs(names: readonly string[]): number[] {
    return names.map((name) => this.pages.get(name)?.editSeq ?? 0);
  }

  /** The versions the host took from this window for these pages: what must publish. */
  needs(names: readonly string[]): { key: string; version: number }[] {
    return names.flatMap((name) => {
      const page = this.pages.get(name);
      return page?.key && page.needed !== null ? [{ key: page.key, version: page.needed }] : [];
    });
  }

  nameOfKey(key: string): string | null {
    return this.byKey.get(key)?.name ?? null;
  }

  // ------------------------------------------------------------- sending (§4.2)

  /** Send the page's unsent input now (hide, switch, a barrier). */
  sendNow(name: string): void {
    const page = this.pages.get(name);
    if (page) this.send(page);
  }

  /** Resolves when the page has no request outstanding (or the client dropped it). */
  whenIdle(name: string): Promise<void> {
    const page = this.pages.get(name);
    if (!page || page.phase.kind === "idle") return Promise.resolve();
    return new Promise((resolve) => page.waiters.push(resolve));
  }

  /** One drain pass: send the scoped pages' input and wait until each is answered,
   * following an Open with its input (bounded; the barrier's final check decides). */
  async drain(names: readonly string[]): Promise<void> {
    await Promise.all(names.map(async (name) => {
      for (let step = 0; step < 3; step += 1) {
        const page = this.pages.get(name);
        if (!page) return;
        if (page.phase.kind !== "idle") await this.whenIdle(name);
        else if (page.on && page.editSeq > page.sentSeq) this.send(page);
        else return;
      }
    }));
  }

  /** Take disk (R4): wait for the outstanding request, consume the unsent input
   * (as the user asked), then discard the version it shows. Input typed during
   * that wait is not what the user gave up: "review-stale", and nothing is
   * discarded; nor is a text the host holds at another version ("stale"). */
  async discard(name: string): Promise<Answered | "review-stale"> {
    const page = this.pages.get(name);
    if (!page?.on) return { took: false, refusal: "not-open" };
    const { editSeq } = page;
    await this.whenIdle(name);
    if (!page.on || this.pages.get(name) !== page) return { took: false, refusal: "not-open" };
    if (page.editSeq !== editSeq) return "review-stale";
    page.sentSeq = page.editSeq;
    page.kinds = [];
    this.unproved.sent(name); // text typed from here on is not what is given up
    return this.request(page, "discard", (id) => this.host.discard(this.session, id, page.key!, page.version ?? STALE_VERSION));
  }

  /** A two-page move (model `wOpTo`): both endpoints open, idle and clean. The
   * planned texts become both pages' text, sent on their versions; `folds` are
   * the roots their projections folded into their pre-blocks. */
  move(source: string, receiver: string, sourceDto: PageDto, receiverDto: PageDto, kinds: EditKinds,
    folds: readonly [Fold | null, Fold | null] = [null, null]): Promise<Answered> {
    const a = this.pages.get(source);
    const b = this.pages.get(receiver);
    const ready = (page: Page | undefined): page is Page =>
      !!page?.on && page.phase.kind === "idle" && page.editSeq === page.sentSeq && page.stash.length === 0;
    if (source === receiver || !ready(a) || !ready(b)) return Promise.resolve({ took: false, refusal: "endpoint-busy" });
    const before = [this.doc.project(source)?.dto, this.doc.project(receiver)?.dto] as const;
    this.doc.install(source, { kind: "page", dto: sourceDto });
    this.doc.install(receiver, { kind: "page", dto: receiverDto });
    const clock = this.editClock;
    for (const page of [a, b]) this.edited(page);
    const id = this.nextId++;
    for (const [page, dto] of [[a, sourceDto], [b, receiverDto]] as const)
      page.phase = { kind: "sending", id, request: "move", editSeq: page.editSeq, instance: this.instanceOf(page), clock: this.editClock, text: { dto } };
    this.sent(a, id, sourceDto, folds[0]);
    this.sent(b, id, receiverDto, folds[1]);
    const answers = Promise.all([a, b].map((page) => new Promise<Answered>((resolve) => page.answered.push(resolve))));
    void this.host.move(this.session, id, [a.key!, sourceDto, a.version ?? STALE_VERSION],
      [b.key!, receiverDto, b.version ?? STALE_VERSION], kinds).then((refusal) => {
      if (refusal) {
        // Not admitted: nothing was sent. Put the endpoints back as they were
        // (both were clean), so no half of the move is ever sent as a submit.
        [a, b].forEach((page, i) => {
          this.unproved.cancel(page.name, clock);
          if (before[i]) this.doc.install(page.name, { kind: "page", dto: before[i]! });
          page.sentSeq = page.editSeq;
        });
      }
      for (const page of [a, b]) this.admitted(page, id, refusal);
    });
    this.onChange();
    return answers.then(([x, y]) => ({ took: x.took && y.took, refusal: x.refusal ?? y.refusal }));
  }

  // ------------------------------------------------------------- freeze (S4, §8)

  /** Freeze pages for a transition: await every acquisition's commit hook (a sheet
   * cell, a title rename, an IME composition ending after blur) and honour its
   * failure: one that cannot commit keeps its input and fails the freeze. */
  async freeze(names: readonly string[]): Promise<{ ok: boolean; failed: string[]; unfreeze: () => void }> {
    for (const name of names) this.frozen.add(name);
    const unfreeze = () => { for (const name of names) this.frozen.delete(name); };
    const hooks = names.flatMap((name) => [...(this.pages.get(name)?.refs ?? [])]
      .filter((ref) => ref.commit).map((ref) => ({ name, commit: ref.commit! })));
    const results = await Promise.all(hooks.map(async ({ name, commit }) => {
      try { return (await commit()) ? null : name; } catch { return name; }
    }));
    const failed = [...new Set(results.filter((name): name is string => name !== null))];
    if (failed.length) unfreeze();
    return { ok: failed.length === 0, failed, unfreeze };
  }

  // ------------------------------------------------------------- cut grants (R7)

  /** Stamp a cut's sources with their host page and this session at the cut. */
  stampCutSources(sources: readonly ClipboardSourcePage[]): HostCutSource[] {
    return sources.map((source) => ({ ...source, key: this.keyOf(source.name), session: this.session }));
  }

  /** The grant still names the same instance, file, host page and session, and
   * the page is neither deleted nor conflicted (preflight and after the barrier). */
  cutSourcesUsable(sources: readonly HostCutSource[]): boolean {
    return sources.length > 0 && new Set(sources.map((source) => source.name)).size === sources.length
      && sources.every((source) => {
        const facts = this.doc.facts(source.name);
        const key = this.keyOf(source.name);
        return cutSourceMatches(source, facts ? { name: source.name, kind: facts.kind, id: facts.path } : undefined,
          facts?.instance ?? null)
          && source.session === this.session
          // Like the file id: a source cut before its Open answered gets its key,
          // and one whose saves all landed closes and has none, on the same
          // instance, which the generation check pins.
          && (source.key === null || key === null || key === source.key)
          && !this.doc.tombstoned(source.name) && !this.conflicted(source.name);
      });
  }

  /** The final synchronous check immediately before identity insertion: usable,
   * and nothing on any source is unsent or unanswered. */
  cutSourcesRetired(sources: readonly HostCutSource[]): boolean {
    return this.cutSourcesUsable(sources) && sources.every((source) => !this.busy(source.name));
  }

  // ------------------------------------------------------------- Concord review (S7)

  /** The review's identity when the user looked at the conflict. */
  reviewTicket(name: string, conflictRev: string): ReviewTicket | null {
    const page = this.pages.get(name);
    const facts = this.doc.facts(name);
    if (!page?.on || !page.observed?.conflict || !facts) return null;
    return { name, instance: facts.instance, session: this.session, editSeq: page.editSeq, version: page.version,
      disk: reviewedDiskToken(conflictRev) };
  }

  /** Apply a reviewed merge. `merge` is the read-only native producer (it may
   * take a while); the review is rechecked only after it returns and the page's
   * own request is answered, immediately before the synchronous capture, so input
   * typed during the merge is never replaced by it. `fold` is the root the
   * reviewed draft's projection folded into its pre-block, when the resolution
   * keeps the draft's pre-block (never for "theirs"). */
  async submitReviewed(ticket: ReviewTicket, merge: () => Promise<PageDto>, fold: Fold | null = null): Promise<Answered | "review-stale"> {
    const merged = await merge();
    await this.whenIdle(ticket.name);
    const page = this.pages.get(ticket.name);
    if (!page?.on || page.editSeq !== ticket.editSeq || page.version !== ticket.version
      || this.doc.facts(ticket.name)?.instance !== ticket.instance || this.session !== ticket.session) return "review-stale";
    // Host text held back during the conflict is the disk the user just
    // reviewed (or older): the merge supersedes it. Drop it and count the merge
    // as input BEFORE installing, so a hold released while the page re-renders
    // (a draft pin's cleanup) cannot put that text back over the merge (GH #800:
    // the window showed the pre-merge file while the host wrote the merge). A
    // disk that moved since the review refuses this submit; the conflict stays
    // and the next review reads the disk afresh.
    page.delivery = null;
    this.edited(page);
    this.put(page, merged);
    const answer = await this.request(page, "submit", (id) =>
      this.host.submit(this.session, id, page.key!, merged, ticket.version ?? STALE_VERSION, ticket.disk, ["replace-page"]), { dto: merged }, fold);
    // The file changed since the review: the question stands, on the page as it was.
    return answer.refusal === "behind" ? "review-stale" : answer;
  }

  // ------------------------------------------------------------- creation (R4)

  /** Create a page: open it, require the disk state the caller expects (none by
   * default: an existing file is "exists" and nothing is written; an `expected`
   * token that no longer holds is refused as "behind", and nothing is written),
   * submit due now, and return once the answered version is published. */
  async createPage(name: string, dto: PageDto,
    options: { kinds?: EditKinds; expected?: DiskToken; refusedNow?: () => string | null; at?: { path: string; day?: number }; requireExpected?: boolean } = {}):
    Promise<{ kind: "created"; key: string; path: string; version: number } | { kind: "exists" } | { kind: "unpublished" }
      | { kind: "refused"; refusal: Refusal | null }> {
    if (options.at && !this.creationSlotMatches(name, options.at.path, true))
      return { kind: "refused", refusal: "conflict" };
    this.state(name).hint = dto.kind;
    const release = this.acquire(name, { at: options.at });
    try {
      await this.whenIdle(name);
      // The caller's preconditions are rechecked after the open's await (P11).
      const refused = options.refusedNow?.() ?? null;
      if (refused) return { kind: "refused", refusal: refused };
      const page = this.pages.get(name);
      if (!page?.on) return { kind: "refused", refusal: page?.refusal ?? "not-open" };
      if (options.at && !this.creationSlotMatches(name, options.at.path)) return { kind: "refused", refusal: "conflict" };
      const disk = page.observed?.disk ?? null;
      const expected = options.expected ?? { kind: "no-file" };
      const current = sameToken(disk, expected);
      // Without a file the host can still hold the page's text, recovered after a crash.
      if (options.expected ? !current && options.requireExpected : !current || page.observed?.held) return { kind: "exists" };
      // The page is held in the format of its host-supplied file path (ORG-CREATED-FORMAT).
      const held = inFileFormat(dto, page.path!);
      const from = this.put(page, held);
      this.edited(page);
      const answer = await this.request(page, "submit", (id) => this.host.submit(this.session, id, page.key!, held,
        current ? page.version ?? STALE_VERSION : STALE_VERSION, null, options.kinds ?? ["create-page"], current ? from : null), { dto: held });
      if (!answer.took || page.needed === null) return { kind: "refused", refusal: answer.refusal };
      const version = page.needed;
      await this.saveNow([page.key!]);
      return await this.published([{ key: page.key!, version }])
        ? { kind: "created", key: page.key!, path: page.path!, version } : { kind: "unpublished" };
    } finally {
      release();
    }
  }

  creationSlotMatches(name: string, path: string, opening = false): boolean {
    const slotPath = this.pages.get(name)?.path;
    if (slotPath !== path && !(opening && !slotPath)) return false;
    for (const slot of this.pages.values()) if (slot.name !== name && slot.path === path) return false;
    return true;
  }

  // ------------------------------------------------------------- block watch

  /** Watch for Tine's own save of a version of `name` whose sent text held every
   * block in `ids`. `proved` turns true, and stays, when a publication wait
   * reports the page's own-save version EQUAL to the newest version the host
   * took, and the DTO it took held them: a later version proves nothing (Use
   * disk leaves the page clean at one without them), an older one is not the
   * text the page holds now. The window's document speaks only through the fold
   * its projection reports with the text it sends (`heldIds`). A watch keeps
   * that one version, however long a save stays blocked, and keeps the page
   * open until it is proved or released. A session change, a release or a
   * successful discard (Use disk) ends it. Null without client state for the page.
   * A watched send walks its outline once and checks each watched id.
   * Publication checks one version per watch. */
  watchBlocks(name: string, ids: readonly string[]): BlockWatch | null {
    const page = this.pages.get(name);
    if (!page || !ids.length) return null;
    const watch: Watch = { ids: [...ids], sent: null, held: null, proved: false, dead: false };
    page.watches.push(watch);
    return {
      get proved() { return watch.proved; },
      release: () => {
        watch.dead = true; watch.ids = []; watch.sent = null; watch.held = null;
        queueMicrotask(() => this.maybeClose(page));
      },
    };
  }

  /** The text request `id` hands `dto`, whose producer folded `fold` into its pre-block, to the host for `page`. */
  private sent(page: Page, id: number, dto: PageDto, fold: Fold | null): void {
    this.unproved.sent(page.name);
    if (!page.watches.length) return;
    page.watches = page.watches.filter((watch) => !watch.dead);
    if (!page.watches.length) return;
    const held = heldIds(dto, fold);
    for (const watch of page.watches) watch.sent = { id, holds: watch.ids.every((block) => held.has(block)) };
  }

  /** The host joined what it took with another program's text: its save writes
   * `dto` at `version`, which holds the watched blocks or does not. */
  private rewatch(page: Page, { risk, version }: MailPage, content: Content | null): void {
    const watches = risk && content?.kind === "page" ? page.watches.filter((watch) => !watch.dead && !watch.proved) : [];
    if (!watches.length || content?.kind !== "page") return;
    const held = heldIds(content.dto, null);
    for (const watch of watches) if (watch.ids.every((block) => held.has(block))) watch.held = version;
  }

  /** The host's own save wrote `version` of the page at `key`. */
  private witnessed(key: string, version: number): void {
    const page = this.byKey.get(key);
    if (!page) return;
    let proved = false;
    for (const watch of page.watches) {
      if (!watch.dead && watch.held === version && !watch.proved) watch.proved = proved = true;
      // Own-save versions only rise: an older taken version is never written now.
      if (watch.held !== null && watch.held < version) watch.held = null;
    }
    // The page stayed open for this watch (`maybeClose`); it may close now.
    if (proved) queueMicrotask(() => this.maybeClose(page));
  }

  /** The page's taken versions no longer name this binding's host buffers. */
  private unwatch(page: Page): void {
    for (const watch of page.watches) { watch.sent = null; watch.held = null; }
  }

  // ------------------------------------------------------------- publication (§4.4, F1)

  saveNow(keys: readonly string[]): Promise<void> {
    return this.host.saveNow(this.session, keys);
  }

  /** Whether every need published under this session (`publication`). */
  async published(needs: readonly PublishedNeed[]): Promise<boolean> {
    return Array.isArray(await this.hostWait(needs, false));
  }

  /** True once every need published under this session: asks again while each
   * bounded host wait passes. Otherwise the files the host refused for (a
   * terminal notice), or none: a refusal naming no file, a failed call, a new
   * session or the client's retirement (which settles a pending wait at once,
   * R3). A true answer, whoever asked it (a close, a barrier, the data
   * revision), discharges the publication debt it covers (J6). */
  async publication(needs: readonly PublishedNeed[]): Promise<true | readonly string[]> {
    const answer = await this.hostWait(needs, false);
    return Array.isArray(answer) ? true : answer.refused;
  }

  /** Current path of the file whose accepted version has published. Null on
   * refusal, retirement or a publication that leaves no file. */
  async publishedPath(need: PublishedNeed): Promise<string | null> {
    const answer = await this.hostWait([need], false);
    if (!Array.isArray(answer)) return null;
    const file = answer.find(({ key, version }) => key === need.key && version >= need.version);
    return file?.rev == null ? null : file.path;
  }

  /** Whether what the host took of page `name` published. Sends nothing. */
  async takenPublished(name: string): Promise<boolean> {
    const page = this.pages.get(name);
    return !page?.key || !this.owing(page) || this.published([{ key: page.key, version: page.needed! }]);
  }

  /** `publication`'s answer for a window leaving this graph for another
   * (tine#1041): true once the host says every need either published or is a
   * page no window has worked on, left to the exact draft the next launch recovers.
   * It is not a publication answer: it marks nothing waited, settles no
   * pending revision and discharges no debt. */
  async departure(needs: readonly PublishedNeed[]): Promise<true | readonly string[]> {
    const answer = await this.hostWait(needs, true);
    return Array.isArray(answer) ? true : answer.refused;
  }

  private async hostWait(needs: readonly PublishedNeed[], departure: boolean): Promise<Exclude<PublishedWait, false>> {
    const session = this.session;
    const covered = new Map(needs.map(({ key, version }) => {
      const page = this.byKey.get(key);
      return [key, { version, page }];
    }));
    while (!this.retired) {
      const result = await Promise.race([this.host.waitPublished(session, needs, departure), this.retirement]);
      if (this.retired || this.session !== session) return { refused: [] };
      if (result === null) continue;
      if (!result) return { refused: [] };
      if ("refused" in result || departure) return result;
      for (const [key, { version, page }] of covered) {
        if (!page?.observed?.conflict) this.unproved.proved(key, version);
        if (page && this.byKey.get(key) === page && !page.observed?.conflict) {
          page.waited = Math.max(page.waited ?? version, version);
        }
      }
      for (const { key, version, rev } of result) {
        this.unproved.proved(key, version);
        this.witnessed(key, version);
        const saved = covered.get(key);
        if (!saved) continue;
        const { page } = saved;
        if (page && this.byKey.get(key) === page && this.known(page)?.version === version) this.doc.published(page.name, rev);
      }
      this.onChange();
      return result;
    }
    return { refused: [] };
  }

  /** The host's publication debt under this session; false (unknown) after a
   * new session or a failed read. */
  async owed(paths: readonly string[] | null): Promise<OwedPage[] | false> {
    const session = this.session;
    const owed = await this.host.owed(session, paths);
    return this.session === session && owed;
  }

  /** Host-authoritative unsaved pages for this session; false on retirement,
   * session change, IPC failure, or timeout. */
  async unsaved(boundMs: number): Promise<UnsavedPage[] | false> {
    const session = this.session;
    if (this.retired) return false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const reply = await Promise.race([
        this.host.unsaved(session),
        this.retirement.then(() => false as const),
        new Promise<false>((resolve) => { timer = setTimeout(() => resolve(false), boundMs); }),
      ]);
      if (this.retired || this.session !== session || !reply) return false;
      return reply;
    } finally { clearTimeout(timer); }
  }

  // ------------------------------------------------------------- typed, not proved

  /** A local change to the page's text: its sequence, the barrier's clock and the unproved record. */
  private edited(page: Page): void {
    page.editSeq += 1;
    this.editClock += 1;
    this.unproved.edited(page.name, this.editClock);
  }

  /** Ask the host about text typed at least `age` ago, one wait a page at a
   * time: a true answer closes its record. O(pages with unproved text). */
  prove(age: number): void {
    for (const need of this.unproved.asks(age)) {
      if (this.asking.has(need.key)) continue;
      this.asking.add(need.key);
      void this.published([need]).finally(() => this.asking.delete(need.key));
    }
  }

  /** Text the host already held unsaved before this window edited anything (a
   * recovered draft, a window reload): record it, so the sign covers it. False
   * when the host did not answer; ask again. Two reads of the held pages. */
  async holdUnsaved(nameOfPath: (path: string) => string): Promise<boolean> {
    const [pages, owed] = await Promise.all([this.unsaved(1500), this.owed(null)]);
    if (!pages || !owed) return false;
    const versions = new Map(owed.map(({ key, version }) => [key, version]));
    for (const { key, path } of pages) {
      const version = versions.get(key);
      if (version !== undefined) this.unproved.hold(key, this.nameOfKey(key) ?? nameOfPath(path), version);
    }
    return true;
  }

  // ------------------------------------------------------------- mail (§3.3, model wRecv)

  receive(mail: PageMail): void {
    if (this.rebinding) { this.rebinding.push(mail); return; }
    if (mail.session !== this.session) return;
    const page = this.byKey.get(mail.key);
    if (!page) {
      if ([...this.pages.values()].some((p) => p.phase.kind === "sending" && p.phase.request === "open"))
        this.unrouted.push(mail);
      return;
    }
    if (page.phase.kind === "sending") { page.stash.push(mail); return; }
    page.path = mail.path;
    const answer = mail.answer;
    if (answer && page.phase.kind === "inFlight" && answer.id === page.phase.id) this.answer(page, mail);
    else this.push(page, mail);
  }

  /** The answer to the page's outstanding request, consumed exactly once (S4). */
  private answer(page: Page, mail: PageMail): void {
    const answer = mail.answer!;
    this.consumed = Math.max(this.consumed, answer.id);
    const { request, instance, clock, text } = page.phase as Exclude<Phase, { kind: "idle" }>;
    page.phase = { kind: "idle" };
    const behind = answer.outcome.kind === "refused" && answer.outcome.reason === "behind";
    if (behind && mail.page && page.on && text?.kinds) {
      // The page went on under this input: again, with the text it was typed on.
      page.version = null;
      page.notice = mail.notice;
      page.sentSeq = Math.min(page.sentSeq, page.editSeq - 1);
      for (const kind of text.kinds) if (!page.kinds.includes(kind)) page.kinds.push(kind);
      this.observe(page, mail.page);
      this.send(page);
      if (page.phase.kind !== "idle") return;
    }
    if (answer.took && (request === "submit" || request === "move") && page.key) this.unproved.took(page.name, clock, answer.version, page.key);
    // Use disk gave up what was typed before it.
    if (request === "discard" && answer.outcome.kind !== "refused") this.unproved.gaveUp(page.name, clock, page.key);
    page.notice = mail.notice;
    // Of a page held only for an answer (`decide`), whoever answered says it.
    const says = page.on || request === "open";
    if (says && answer.outcome.kind === "refused" && !behind) page.refusal = answer.outcome.reason;
    const result: Answered = { took: answer.took, refusal: answer.outcome.kind === "refused" ? answer.outcome.reason : null };
    for (const watch of page.watches) {
      // Use disk can retain ids on an equal install. End the watch before
      // considering a close or a later own save of those ids.
      if (request === "discard" && result.refusal === null && !watch.proved) watch.dead = true;
      if (watch.sent?.id !== answer.id) continue;
      // The host's buffer is this text now: an earlier taken version is superseded.
      if (answer.took) watch.held = watch.sent.holds ? answer.version : null;
      watch.sent = null;
    }
    // Text held from before the host took this window's input must never be
    // installed over that input: the host's conflict carries the other side.
    if (answer.took) page.delivery = null;
    if (!mail.page || !says) {
      // The host released the page (an Open whose read failed holds
      // nothing): a failed Open keeps the text and shows the refusal.
      this.unbind(page);
      this.settled(page, result);
      if (!page.refs.size && page.editSeq === page.sentSeq && !this.hasPending(page)) this.drop(page);
      return;
    }
    if (request === "open") {
      page.on = true;
      // Text the host held from before is not in its file yet: let go now, the
      // page would be read from that file again.
      if (mail.page.risk && !mail.page.conflict) page.needed = mail.page.version;
    }
    // A took answer is this request's text: it is the baseline of the page
    // instance that sent it, never of a same-name replacement loaded since.
    if (answer.took) page.needed = answer.version;
    const takenHere = answer.took && instance === this.instanceOf(page);
    if (takenHere) {
      const { rev } = mail.page.text.kind === "unchanged" ? mail.page.text : {};
      this.remember(page, rev, answer.version);
      if (rev) this.doc.took(page.name);
      if (text) this.doc.typedOn(page.name, text.dto);
    }
    // After the took revision is known, so a disk that already holds it proves it.
    this.observe(page, mail.page);
    const content = this.contentOf(mail.page);
    this.rewatch(page, mail.page, content);
    const newer = page.editSeq > page.sentSeq;
    // A refusal's text is the rollback of the window's own request; a discard,
    // move or close answer is no external change: none of them is asked.
    // Nor is a text joined with what the page had gone on to this window's own.
    const joined = text ? !!text.behind && content?.kind === "page" && wordsOf(content.dto) !== wordsOf(text.dto) : request === "submit";
    const own = request === "submit" && takenHere && !joined && answer.version === mail.page.version;
    if (own && content?.kind === "page") content.own = OWN;
    const asks = !own && (request === "open" || request === "submit") && answer.outcome.kind !== "refused" && asksAlways(mail.page);
    const kept = newer || this.holds(page, content);
    const asked = !kept && !!content && asks && this.doc.holdsPush(page.name, content);
    if (kept || asked) {
      // Local input (or a component draft) newer than this request keeps its
      // text. It moves to the answer's version only when the host took the
      // request's text and joined nothing else with it; an Open grants a version only by the baseline rule (D-b),
      // never to text kept instead of the answer's ("always ask"); otherwise it
      // keeps the version it was typed on.
      if (answer.took) page.version = joined ? null : answer.version;
      else if (!asked && request === "open" && this.openGrants(page, mail.page)) page.version = mail.page.version;
      if (!newer && content) page.delivery = { kind: "mail", content, version: mail.page.version, asks };
      else if (page.delivery?.kind === "mail" || (content?.kind === "page" && page.delivery?.kind === "removed")) page.delivery = null;
    } else if (content) {
      this.install(page, content, mail.page.version);
    } else if (answer.took) {
      page.version = answer.version;
    }
    // Observers see the answer together with the close it may start: a
    // settled page that is closing is still busy, never briefly idle.
    this.settled(page, result, false);
    if (page.editSeq > page.sentSeq) this.schedule(page);
    this.maybeClose(page);
    this.onChange();
  }

  /** Mail without an answer for this page: observation always; text only for an
   * idle, clean, unheld page. Notice-only mail never releases held content. */
  private push(page: Page, mail: PageMail): void {
    page.notice = mail.notice;
    if (!mail.page || !page.on) return;
    this.observe(page, mail.page);
    const content = this.contentOf(mail.page);
    this.rewatch(page, mail.page, content);
    if (!content) { this.onChange(); this.maybeClose(page); return; }
    const asks = asksAlways(mail.page);
    if (page.phase.kind === "idle" && page.editSeq === page.sentSeq && !this.holds(page) && !(asks && this.doc.holdsPush(page.name, content)))
      this.install(page, content, mail.page.version);
    else page.delivery = { kind: "mail", content, version: mail.page.version, asks };
    this.onChange();
    this.maybeClose(page);
  }

  /** A hold ended (unpin, an editor left, a block move finished, or the user took
   * the held external change when `acceptPush`): install held content if no local
   * input exists and nothing is outstanding; input typed meanwhile is sent with
   * the text it was typed on. */
  release(name: string, acceptPush = false): void {
    const page = this.pages.get(name);
    if (!page) return;
    this.reevaluate(page, acceptPush);
    this.maybeClose(page);
    this.onChange();
  }

  // ------------------------------------------------------------- internals

  private state(name: string): Page {
    let page = this.pages.get(name);
    if (!page) {
      page = { name, key: null, path: null, on: false, version: null, editSeq: 0, sentSeq: 0, phase: { kind: "idle" }, stash: [],
        baseline: null, observed: null, notice: null, delivery: null, readyWaiters: new Map(), needed: null, waited: null, waiting: null, retry: null, saved: null, refusal: null, refs: new Set(),
        kinds: [], timer: null, burst: null, waiters: [], answered: [], watches: [] };
      this.pages.set(name, page);
    }
    return page;
  }

  private instanceOf(page: Page): number | null {
    return this.doc.facts(page.name)?.instance ?? null;
  }

  private holds(page: Page, content?: Content | null): boolean {
    // An ordinary editor takes external reloads but never reopens by
    // position on a split caused by the user's own keystrokes.
    return [...page.refs].some(({ pin }) => pin === "editor" ? content?.kind === "page" && content.own === OWN : pin) || this.doc.holds(page.name);
  }

  private hasPending(page: Page): boolean {
    return page.delivery !== null || page.readyWaiters.size > 0;
  }

  private handoverCloseStash(page: Page, stash: readonly PageMail[], closedPath: string | null, closedKind: PageKind): void {
    if (page.delivery?.kind === "mail") page.delivery = null;
    const stashed = [...stash].reverse().find(
      (mail) => mail.session === this.session && !mail.answer && mail.page && mail.page.text.kind !== "unchanged",
    );
    if (!stashed?.page) return;
    const removed = stashed.page.text.kind === "no-file";
    if (!removed && page.delivery?.kind === "reread") return;
    page.delivery = {
      kind: removed ? "removed" : "reread",
      change: { name: page.name, kind: closedKind, path: stashed.path || closedPath || undefined, created: false, removed },
      own: false,
    };
  }

  private reevaluate(page: Page, acceptPush = false): void {
    if (page.delivery?.kind !== "mail" || page.phase.kind !== "idle") return;
    if (page.editSeq > page.sentSeq) { page.delivery = null; return; }
    const { content, version, asks } = page.delivery;
    if (this.holds(page, content) || (!acceptPush && asks && this.doc.holdsPush(page.name, content))) return;
    this.install(page, content, version);
  }

  private open(page: Page, at?: { path: string; day?: number }): void {
    if (page.on || page.phase.kind !== "idle" || this.rebinding) return;
    const facts = this.doc.facts(page.name);
    const mine = this.known(page);
    const baseline = facts ? { ...facts, rev: mine?.rev ?? facts.rev, version: mine?.version ?? null, entry: false } : null;
    page.baseline = baseline;
    page.refusal = null;
    const id = this.nextId++;
    page.phase = { kind: "sending", id, request: "open", editSeq: page.sentSeq, instance: facts?.instance ?? null, clock: this.editClock };
    const proposalDay = !facts?.path && at ? at.day : facts?.proposalDay;
    void this.host.open(this.session, id, { name: page.name, kind: facts?.kind ?? page.hint ?? "page", path: facts?.path ?? at?.path ?? null,
      ...(proposalDay === undefined ? {} : { proposalDay }) })
      .then((reply) => {
      if (this.pages.get(page.name) !== page || page.phase.kind !== "sending" || page.phase.id !== id) return;
      if ("reason" in reply) { this.admitted(page, id, reply); return; }
      page.key = reply.key;
      page.path = reply.path;
      if (page.baseline) page.baseline.entry = reply.baselineEntry;
      this.byKey.set(reply.key, page);
      const mine = this.unrouted.filter((mail) => mail.key === reply.key);
      this.unrouted = this.unrouted.filter((mail) => mail.key !== reply.key);
      page.stash.unshift(...mine);
      this.admitted(page, id, null);
    });
    this.onChange();
  }

  /** The baseline rule (D-b; R5, S5): input typed before the Open's answer is
   * granted the answered version when the host still holds the page at the
   * version this instance's text is (a reopen), or when the answer is clean, its
   * buffer is the disk's bytes, and those bytes are the ones the input's text
   * was installed from, on the same entry, kind, format and page instance.
   * Anything else (unknown revision, a held or notice-only observation, another
   * file with the same bytes) keeps no version: the input is sent with the text
   * it was typed on. */
  private openGrants(page: Page, mail: MailPage): boolean {
    const base = page.baseline;
    if (!base || this.doc.facts(page.name)?.instance !== base.instance) return false;
    if (base.version !== null && mail.version === base.version) return true;
    if (base.rev.kind === "unknown" || mail.conflict || mail.risk) return false;
    const disk = mail.disk ?? null;
    if (mail.text.kind === "no-file") return base.rev.kind === "no-file" && disk?.kind === "no-file";
    if (mail.text.kind !== "page" || base.rev.kind !== "file" || !base.entry) return false;
    const dto = mail.text.dto;
    return dto.kind === base.kind && (dto.format ?? "md") === base.format
      && disk?.kind === "file" && disk.rev === base.rev.rev && dto.rev === disk.rev;
  }

  private observe(page: Page, mail: MailPage): void {
    const fresh = !sameToken(page.observed?.disk, mail.disk);
    const { text } = mail;
    page.observed = { disk: mail.disk ?? null, conflict: mail.conflict, unremoved: !!mail.unremoved,
      held: text.kind === "page" || (text.kind === "unchanged" && (!!text.rev || !!page.observed?.held)) };
    // Host observation proving the file exists supersedes any deferred removal (Quint C7).
    if (mail.disk?.kind === "file" && page.delivery?.kind === "removed") page.delivery = null;
    // A new disk observation holding the text's bytes proves it published. A
    // repeated token is the host's retained observation, which a completed save
    // does not refresh: it may predate the input whose bytes it matches.
    const disk = mail.disk, known = this.known(page);
    if (!fresh || disk?.kind !== "file" || known?.rev.kind !== "file" || known.rev.rev !== disk.rev) return;
    if (page.key && known.version !== null) this.unproved.proved(page.key, known.version);
    this.doc.published(page.name, disk.rev);
  }

  /** What this client last installed or had taken on the page's loaded instance. */
  private known(page: Page) {
    const known = this.installed.get(page.name);
    return known && known.instance === this.instanceOf(page) ? known : null;
  }

  private contentOf(mail: MailPage): Content | null {
    if (mail.text.kind === "page") return { kind: "page", dto: mail.text.dto };
    if (mail.text.kind === "no-file") return { kind: "no-file" };
    return null;
  }

  private install(page: Page, content: Content, version: number): void {
    this.doc.install(page.name, content);
    page.version = version;
    page.delivery = null;
    this.remember(page, content.kind === "no-file" ? null : content.dto.rev ?? undefined, version);
  }

  /** The text's revision and version after host content or a took answer:
   * `null` is no file, `undefined` unknown. Held and notice-only mail never
   * reach here, so they never advance the baseline (S5). */
  private remember(page: Page, rev: string | null | undefined, version: number): void {
    const instance = this.doc.facts(page.name)?.instance;
    if (instance === undefined) return;
    this.installed.set(page.name, { instance, version, rev: rev === null ? { kind: "no-file" }
      : rev === undefined ? { kind: "unknown" } : { kind: "file", rev } });
  }

  private schedule(page: Page): void {
    if (!page.on || page.phase.kind !== "idle") return;
    if (page.timer) clearTimeout(page.timer);
    const now = Date.now();
    page.burst ??= now;
    const wait = Math.max(0, Math.min(SEND_DEBOUNCE_MS, page.burst + SEND_MAX_WAIT_MS - now));
    page.timer = setTimeout(() => { page.timer = null; this.send(page); }, wait);
  }

  private send(page: Page): void {
    if (page.timer) { clearTimeout(page.timer); page.timer = null; }
    page.burst = null;
    if (!page.on || page.phase.kind !== "idle" || page.editSeq === page.sentSeq || this.pages.get(page.name) !== page) return;
    const text = this.doc.project(page.name);
    if (!text) return;
    const { dto } = text;
    const kinds = page.kinds.length ? page.kinds : ["replace-page" as const];
    page.kinds = [];
    const from = page.version === null ? this.doc.facts(page.name)?.text ?? null : null;
    void this.request(page, "submit", (id) => this.host.submit(this.session, id, page.key!, dto,
      page.version ?? STALE_VERSION, null, [kinds[0], ...kinds.slice(1)], from), { dto, behind: !!from, kinds }, text.fold);
  }

  /** Show `dto`, made in this window from the page's text and not the host's yet. */
  private put(page: Page, dto: PageDto): PageDto | null {
    const from = this.doc.facts(page.name)?.text ?? null;
    this.doc.install(page.name, { kind: "page", dto });
    if (from) this.doc.typedOn(page.name, from);
    return from;
  }

  /** Capture synchronously and send; resolves with the request's answer. `text` is
   * the page text this request hands to the host, when it hands one, and `fold`
   * the root its producer folded into its pre-block. A submit without one leaves
   * what was typed since the last send to be sent. */
  private request(page: Page, request: Request, call: (id: number) => Promise<PageRefusal | null>,
    text?: SentText, fold: Fold | null = null): Promise<Answered> {
    const id = this.nextId++;
    if (text) this.sent(page, id, text.dto, fold);
    const editSeq = request === "submit" && !text ? page.sentSeq : page.editSeq;
    page.phase = { kind: "sending", id, request, editSeq, instance: this.instanceOf(page), clock: this.editClock, text };
    const answered = new Promise<Answered>((resolve) => page.answered.push(resolve));
    void call(id).then((refusal) => {
      if (refusal) for (const kind of text?.kinds ?? []) if (!page.kinds.includes(kind)) page.kinds.push(kind);
      this.admitted(page, id, refusal);
    });
    // A clean page (a close, a discard) turns busy here: say so, or the
    // results gate closes unseen and its reopening reruns nothing.
    this.onChange();
    return answered;
  }

  /** The command returned: admitted (the captured input is now the host's), or
   * refused (nothing was sent; the text stays and the reason is shown). */
  private admitted(page: Page, id: number, refusal: PageRefusal | AliasOpenRefusal | null): void {
    if (page.phase.kind !== "sending" || page.phase.id !== id) return;
    if (refusal) {
      if (page.on || page.phase.request === "open") page.refusal = refusal;
      page.phase = { kind: "idle" };
      for (const watch of page.watches) if (watch.sent?.id === id) watch.sent = null;
      const stash = page.stash;
      page.stash = [];
      this.settled(page, { took: false, refusal });
      for (const mail of stash) this.receive(mail);
      return;
    }
    const stash = page.stash;
    page.stash = [];
    if (page.phase.request === "close") {
      // A close is never answered (model wClose/upClose): admitted, this
      // window's view of the page has ended. Input typed or acquired
      // meanwhile reopens it; otherwise any stashed push hands over into the
      // pending slot so it delivers once replaceable (Quint C4/C5/C6).
      // Close has no mail answer: its admitted command reply is its receipt.
      this.consumed = Math.max(this.consumed, id);
      page.phase = { kind: "idle" };
      const closedPath = page.path;
      const closedKind = page.hint ?? this.doc.facts(page.name)?.kind ?? "page";
      this.unbind(page);
      const reopen = page.refs.size > 0 || page.editSeq > page.sentSeq;
      if (!reopen) this.handoverCloseStash(page, stash, closedPath, closedKind);
      this.settled(page, { took: false, refusal: null }, false);
      if (reopen) this.open(page);
      else if (!this.hasPending(page)) this.drop(page);
      for (const mail of stash) this.receive(mail);
      this.onChange();
      return;
    }
    if (page.phase.request === "submit" || page.phase.request === "move") page.sentSeq = page.phase.editSeq;
    page.phase = { ...page.phase, kind: "inFlight" };
    for (const mail of stash) this.receive(mail);
    this.onChange();
  }

  /** The page is no longer this window's view of a host page. */
  private unbind(page: Page): void {
    this.unwatch(page);
    if (page.on) this.doc.released(page.name);
    page.on = page.wanted = false;
    if (page.key) this.byKey.delete(page.key);
    page.key = null;
    page.path = null;
    page.version = null;
  }

  private settled(page: Page, answer: Answered, changed = true): void {
    for (const resolve of page.answered.splice(0)) resolve(answer);
    for (const resolve of page.waiters.splice(0)) resolve();
    if (changed) this.onChange();
  }

  private owing(page: Page): boolean {
    return page.needed !== null && (page.waited === null || page.waited < page.needed);
  }

  /** What makes the host answer a publication wait false for a page it holds:
   * a conflict, a third failed save, a third failed index publication. */
  private terminal(page: Page): boolean {
    return !!(page.observed?.conflict || page.notice?.saveError || page.notice?.indexError);
  }

  private maybeClose(page: Page): void {
    if (this.pages.get(page.name) !== page || page.refs.size || page.phase.kind !== "idle"
      || page.editSeq > page.sentSeq || page.timer || this.terminal(page)
      // The host still owes this page's save (a failed attempt): it stays
      // open, so its notice stays live and the close prompt lists it (Q-TS5).
      || (page.notice?.failures ?? 0) > 0
      // A capture not yet proved stays watched: a closed page could not see
      // the version that holds it come back (a block moved out and back).
      || page.watches.some((watch) => !watch.dead && !watch.proved)) return;
    // Host content a hold (pin, move) kept back is installed before the close;
    // while the hold lasts the page stays open, so its release still installs
    // it. A push held for the user's decision is the document's (holdsPush).
    if (page.delivery?.kind === "mail") this.reevaluate(page);
    if (page.delivery?.kind === "mail" && this.holds(page)) return;
    if (!page.on) { if (!this.hasPending(page)) this.drop(page); return; }
    // A version the host took from this window stays the window's until a
    // true publication answer (J6, completing Q-TS5): only that lets go. A
    // new session or the client's retirement drops the page instead.
    if (this.owing(page)) {
      if (page.waiting !== page.needed && !page.retry) this.awaitPublication(page, page.key!, page.needed!);
      return;
    }
    if (!page.wanted && (page.saved || page.notice?.taken.length)) return;
    void this.request(page, "close", (id) => this.host.close(this.session, id, page.key!));
  }

  /** Only a true answer is a publication witness (B1). A false one a terminal
   * notice explains keeps the page while the notice stands (its mail runs
   * `maybeClose` again); any other false (a failed call, a host that ended)
   * keeps it and asks again after a pause. */
  private awaitPublication(page: Page, key: string, version: number): void {
    page.waiting = version;
    void this.published([{ key, version }]).then((published) => {
      if (page.waiting === version) page.waiting = null;
      if (this.pages.get(page.name) !== page) return;
      if (published && this.savedOpenMs) {
        if (page.saved) clearTimeout(page.saved);
        page.saved = setTimeout(() => { page.saved = null; this.maybeClose(page); }, this.savedOpenMs);
      }
      if (!published && !this.terminal(page)) {
        page.retry = setTimeout(() => { page.retry = null; this.maybeClose(page); }, PUBLICATION_RETRY_MS);
      }
      this.maybeClose(page);
      this.onChange();
    });
  }

  /** The window let go of the page for good (an alias draft landed in its
   * owner): its unsent input is abandoned and the page closes. */
  forget(name: string): void {
    const page = this.pages.get(name);
    if (!page) return;
    page.refs.clear();
    this.unproved.forget(name, page.key);
    page.editSeq = page.sentSeq;
    page.kinds = [];
    if (page.timer) { clearTimeout(page.timer); page.timer = null; }
    page.burst = null;
    this.maybeClose(page);
  }

  /** The user's answer for a text listed without a file, a request of its page like any other (`keep`: it becomes that
   * page). Unsent input goes first: it is another text. A page not open here is held for the answer only. */
  async decide({ key, path, version, page: listed }: UnsavedPage, keep: boolean): Promise<Answered> {
    const name = this.nameOfKey(key) ?? listed?.name ?? key;
    await this.drain([name]);
    const page = this.byKey.get(key) ?? this.state(this.keyOf(name) ? key : name);
    // Input still on its way, or a newer host text a pin keeps out of this window's page: not the text shown there.
    if (this.busy(page.name) || (page.on && (page.version ?? 0) < version)) return { took: false, refusal: "stale" };
    if (!page.on) { page.key = key; page.path = path; this.byKey.set(key, page); }
    const text = keep && page.on ? this.doc.project(page.name) : null;
    const answer = await this.request(page, keep ? "submit" : "discard",
      (id) => this.host.discard(this.session, id, key, version, keep), text ?? undefined, text?.fold);
    if (!page.on && this.pages.get(page.name) === page) {
      this.unbind(page); // whoever asked for it or typed on it meanwhile opens it now
      if (page.refs.size || page.editSeq > page.sentSeq) this.open(page); else this.maybeClose(page);
    }
    return answer;
  }

  /** The user's answer about the words another program took out of the page
   * (`MailNotice.taken`): `putBack` makes them part of the page as it is now,
   * once what was typed since is in the file. */
  async answerTaken(name: string, putBack: boolean): Promise<Answered> {
    await this.drain([name]);
    const page = this.pages.get(name);
    if (putBack && page?.key && page.version !== null) {
      await this.saveNow([page.key]);
      await this.published([{ key: page.key, version: page.version }]);
    }
    if (!page?.on || page.phase.kind !== "idle") return { took: false, refusal: "stale" };
    const call = (id: number) => this.host.answerTaken(this.session, id, page.key!, putBack);
    if (putBack) return this.request(page, "submit", call);
    return { took: false, refusal: await call(this.nextId++) };
  }

  /** Set by `retire`: a barrier over this client never succeeds again. */
  retired = false;
  private endRetirement: () => void = () => {};
  /** Settles (as one bounded wait passing) when the client retires. */
  private readonly retirement = new Promise<null>((resolve) => { this.endRetirement = () => resolve(null); });

  /** The binding ended (a graph switch, a store reset): every page's
   * outstanding request and publication wait settles unanswered (false);
   * nothing is sent or waited on again. */
  retire(): void {
    this.retired = true;
    this.endRetirement();
    for (const page of [...this.pages.values()]) this.drop(page);
    this.unrouted = [];
    this.installed.clear();
    this.unproved.clear();
  }

  private drop(page: Page): void {
    this.unwatch(page);
    if (page.timer) clearTimeout(page.timer);
    if (page.retry) clearTimeout(page.retry);
    if (page.saved) clearTimeout(page.saved);
    if (page.key) this.byKey.delete(page.key);
    page.delivery = null;
    page.readyWaiters.clear();
    this.pages.delete(page.name);
    page.phase = { kind: "idle" };
    this.settled(page, { took: false, refusal: "rebound" });
  }
}

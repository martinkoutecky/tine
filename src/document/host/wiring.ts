// The window's page persistence (STEP3-DESIGN §4; plan v3 P2b): one `HostClient`
// per graph binding over the `page_*` commands, the document port over the
// working set, and the facade the document module calls (`markDirty`,
// `flushPage`, `createPage`, conflicts, transfers, deletion). This is the only
// module that issues `page_*` commands (guard: boundary.guard.test.ts); every
// page write is the host's (the audited save path).

import { createComputed, createEffect, createRoot, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import { backend, resetRefreshReads } from "../../interface";
import type { AliasOpenRefusal } from "../../interface";
import { captureTransferRollback } from "../history";
import { benchEvent } from "../benchEvents";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated } from "../../binding";
import type { ClipboardSourcePage } from "../clipboardSlot";
import type { EditKinds } from "../../editKind";
import type { DiskToken, EditKind, PageOperation, PageRefusal, PublishedNeed, UnsavedPage } from "../../interface/ipc.gen";
import { editingId } from "../editorController";
import { pagePropertyEntries, propertyKeyIdentities } from "../../text";
import { errorFamily } from "../../errorFamily";
import { bindingOwner, ownedWhen, readOwned, readOwnedResource, writeOwned } from "../../owned";
import { bumpPageInventoryRev } from "../../graphSession";
import { changed, installOwnPublication, noteOwnPublication, pendingDataRevision } from "../../changeKeys";
import type { GraphChange } from "../../graphAnswers";
import { notifyDocumentChange } from "../changeNotice";
import { dismissToast, pushToast, pushToastUnique } from "../../toasts";
import { msg, renderEnglish, type Msg, type UiText } from "../../i18n";
import type { BlockDto, MergeDecision, PageDto, PageKind } from "../../types";
import { openUnsavedRecovery } from "../../unsavedRecovery";
import { assetWritesStarted, pendingAssetWrites } from "../assetWrites";
import { aliasDraftBlocks, appendAliasDraft, emptyPage, pageToDto, projectPage, replaceLandedAliasDraft, type Fold } from "../convert";
import { isBlockMoving } from "../edits/moves";
import { adoptFoldedPageHeader, pageWritable, reportInvalidPageHeaderOnExit } from "../edits/properties";
import { graphRewriteFrozen, onGraphRewriteThaw } from "../graphRewriteState";
import { replayObservedChange, type ExternalChangeUi } from "../external";
import { pageInstanceGeneration, rekeyPageInstance } from "../instance";
import { doc, loadedPage, loadedPageByPath, pageReadOnly, setPageId, type SlotName } from "../model";
import { loadedAddress } from "../dayDestination";
import { pageIdentityKey } from "../../pageIdentity";
import { ownerFileOf } from "../../names";
import { alwaysAskHolds, untakenTexts, draftPinned, ensurePageLoaded, forgetPage, installPageContent, installWindowText, rekeyPageIdentityByPath, reloadDisposition, reportPageLoadRefusal, textPinned } from "../workingSet";
import { admitRead, invalidatePageRead } from "../readAdmission";
import { applyOwnerPageRename } from "../graphRewrite";
import { HostClient, reviewedDiskToken, type BaselineRev, type BlockWatch, type DocumentPort, type HostCutSource } from "./client";
import { runSequence } from "./planner";
import { planSteps } from "./transferPlan";
import type { HostPort } from "./protocol";
import type { MailNotice, PageMail } from "../../interface/ipc.gen";
import type { Unwritten } from "./unproved";
import { settle, UNBOUND, unpublishedAfterDrain, unsettled, type Unsettled } from "./settle";
import { beginResultsChange, installResultsPendingGate, resetResultsEpoch } from "../queryResultsEpoch";

// ------------------------------------------------------------------ state

let client: HostClient | null = null;
/** The client answered `bind`: commands carry its session. */
let bound = false;
/** Edits made before the binding's session is known, replayed at bind. */
const early = new Map<string, EditKind[]>();
/** The file revision each loaded page's text was installed from or saved as
 * (page reads, Quick Capture, and the document port's baseline facts). */
const baseRev = new Map<string, string | null>();
/** The host text each loaded page's text was typed on (`PageFacts.text`). */
const typedOn = new Map<string, PageDto>();
/** Pages being deleted or deleted here: no input until refusal or reload. */
const deletedPages = new Set<string>();
/** Transfer endpoints (§8): frozen, with the host's text held apart from the display. */
const transferPages = new Set<string>();
const speculation = new Map<string, PageDto>();
const titleIntents = new Set<string>();
/** Alias drafts handed to their owner (L13, audit L9-05): until publication
 * and draft retirement, a retry replaces that copy, never appends again. */
const landedAliasDrafts = new Map<string, { owner: string; blocks: BlockDto[]; generation: number | null }>();
const landing = new Set<string>();
let inventoryPending = false;
/** Files whose text the host held beside them when this window bound: found
 * after a crash, or kept from a closed window. Each stands under its path, and
 * one without a file under its page's name too. A page takes no input until it
 * shows that text (`showHeld`), so a key can never take its place. */
const [unshown, setUnshown] = createSignal<ReadonlyMap<string, string> | null>(null);
const nameEntry = (name: string) => `name:${pageIdentityKey(name)}`;

/** The held file loaded page `name` does not show yet. O(1). */
function unshownFile(name: string): string | undefined {
  const held = unshown();
  if (!held?.size) return undefined;
  const page = loadedPage(name);
  return page && held.get(loadedAddress(page) ?? nameEntry(name));
}

const [conflictList, setConflictList] = createSignal<string[]>([]);
/** Moves when `conflictReason` of a page in `conflictList` does. */
const [comparisonRevision, setComparisonRevision] = createSignal(0);
let comparisonKey = "";
/** Moves whenever a page's busy, conflicted, open or frozen state changes. */
const [hostRevision, setHostRevision] = createSignal(0);
let stateKey = "";
installResultsPendingGate(() => {
  hostRevision();
  return pendingDataRevision() || early.size > 0
    || !!client?.names().some(name => client!.busy(name) || client!.owes(name));
});
installResultsPendingGate(() => {
  hostRevision();
  return transferPages.size > 0
    || !!client?.names().some(name => client!.conflicted(name) || client!.holdsContent(name));
});

function host(): HostClient | null {
  return bound ? client : null;
}

function ensureClient(): HostClient {
  if (!client) {
    const next: HostClient = new HostClient(hostPort(), portFor(() => client === next),
      { pending: pendingAssetWrites, started: assetWritesStarted });
    next.onChange = hostChanged;
    client = next;
  }
  return client;
}

/** Whether the graph publication belongs to a save submitted by this window. */
export function windowWrotePublication(writerSession: number | undefined): boolean {
  return writerSession !== undefined && writerSession === host()?.session;
}

// ------------------------------------------------------------------ ports

const failed = (error: unknown): PageRefusal => ({ reason: "failed", message: String(error) });

/** `page_save_now` only moves a due save earlier: if it fails the host still
 * saves on its own cadence, and the barrier's next `page_wait` on the same
 * bridge reports the failure as a failed barrier. */
function ignoreSaveHintFailure(_error: unknown): void {}

// A lost flush answer is harmless: the owner stops waiting and refuses the
// command-line write as `page-busy`; nothing is written.
function ignoreLostFlushAnswer(_error: unknown): void {}

function hostPort(): HostPort {
  return {
    windowReloaded: () => backend().pageWindowReloaded(),
    open: async (session, id, page) => {
      const reply = await backend().pageOpen(session, id, page).catch(failed);
      if ("reason" in reply && reply.reason === "alias") queueAliasLanding(page.name, reply.owners);
      return reply;
    },
    submit: async (session, id, key, dto, version, resolve, kinds, from) => {
      const refusal = await backend().pageSubmit(session, id, key, dto, version, resolve, kinds, from).catch(failed);
      if (!refusal) admittedText(key, dto);
      return refusal;
    },
    move: (session, id, source, receiver, kinds) => backend().pageMove(session, id, source, receiver, kinds).catch(failed),
    answerTaken: (session, id, key, putBack) => backend().pageAnswerTaken(session, id, key, putBack).catch(failed),
    discard: (session, id, key, version, keep) => backend().pageDiscard(session, id, key, version, keep).catch(failed),
    close: (session, id, key) => backend().pageClose(session, id, key).catch(failed),
    saveNow: (session, keys) => backend().pageSaveNow(session, keys).catch(ignoreSaveHintFailure),
    // One bounded wait (F1); a failed call is a failed barrier, never success.
    waitPublished: (session, needs, departure) => backend().pageWait(session, needs, 5000, departure).catch(() => false),
    // No answer (another session, a failed read) is unknown debt, never "none".
    owed: (session, paths) => backend().pageOwed(session, paths).then((owed) => owed ?? false).catch(() => false as const),
    // No answer (another session, timeout, failed call) marks the report incomplete.
    unsaved: (session) => backend().pageUnsaved(session).then((pages) => pages ?? false).catch(() => false as const),
  };
}

const documentPort: DocumentPort = {
  facts(name) {
    const page = loadedPage(name);
    const instance = page ? pageInstanceGeneration(name) : null;
    if (!page || instance === null) return null;
    const known = baseRev.get(name);
    const rev: BaselineRev = !page.id || known === null ? { kind: "no-file" }
      : known === undefined ? { kind: "unknown" } : { kind: "file", rev: known };
    return { instance, path: page.id ?? page.proposalPath ?? null, proposalDay: !page.id && page.proposalPath ? page.day : undefined,
      kind: page.kind, format: page.format ?? "md", rev, text: typedOn.get(name) ?? { ...emptyPage(name, page.kind), format: page.format } };
  },
  project(name) {
    // A planned move's held-apart text: its fold travels with the move's steps.
    const held = speculation.get(name);
    return held ? { dto: held, fold: null } : projectPage(name);
  },
  install(name, content) {
    const dto = content.kind === "page" ? content.dto : null;
    if (transferPages.has(name)) {
      const page = loadedPage(name);
      speculation.set(name, dto ?? { ...emptyPage(name, page?.kind ?? "page"), rev: null });
      return;
    }
    installPageContent(name, dto, client?.pathOf(name), content.kind === "page" && !!content.own);
  },
  holds: textPinned,
  holdsPush: (name, content) => alwaysAskHolds(name, content),
  tombstoned: (name) => deletedPages.has(name),
  took(name) { invalidatePageRead(name); },
  published(name, rev) {
    baseRev.set(name, rev);
    // A page created here is its file from the save on.
    const path = rev !== null && !loadedPage(name)?.id && client?.pathOf(name);
    if (path && loadedPage(name)) setPageId(name, path);
  },
  typedOn: (name, text) => { typedOn.set(name, text); },
  released: invalidatePageRead,
};

/** The document port for one binding's client: a client the binding has
 * replaced (a graph switch, a restore) changes nothing in this window's
 * document, so a late Open answer cannot install the old graph's text into a
 * same-named page of the new one (I-20). */
function portFor(current: () => boolean): DocumentPort {
  return {
    ...documentPort,
    install: (name, content) => { if (current()) documentPort.install(name, content); },
    holdsPush: (name, content) => current() && documentPort.holdsPush(name, content),
    took: (name) => { if (current()) documentPort.took(name); },
    published: (name, rev) => { if (current()) documentPort.published(name, rev); },
    typedOn: (name, text) => { if (current()) documentPort.typedOn(name, text); },
    released: name => { if (current()) documentPort.released(name); },
  };
}

/** The host took a text: the page now has its file, and a folded page header is
 * the page's header (what a save used to adopt). */
function admittedText(key: string, dto: PageDto): void {
  const name = client?.nameOfKey(key) ?? dto.name;
  const page = loadedPage(name);
  if (!page) return;
  const path = client?.pathOfKey(key);
  if (!page.id && path) {
    setPageId(name, path);
    inventoryPending = true;
  }
  if (dto.pre_block) adoptFoldedPageHeader(name, dto.pre_block);
  if (path) queueMicrotask(() => void settleTitleIdentity(name, path, dto));
}

// ------------------------------------------------------------------ lifecycle

/** Bind this window to the graph's page host (after a graph load). A second
 * call for the same binding (a restore relaunched the host) rebinds. */
export async function bindHost(options: { refreshLoaded?: boolean; held?: readonly UnsavedPage[] } = {}): Promise<void> {
  if (options.held) setUnshown(new Map(options.held.flatMap(({ path, page }) =>
    [[path, path] as const, ...page ? [[nameEntry(page.name), path] as const] : []])));
  listen();
  watch();
  if (client && bound) {
    await client.rebind();
    if (options.refreshLoaded) await refreshLoadedHostPages(client);
    hostChanged();
    return;
  }
  const next = ensureClient();
  bound = false;
  try {
    await next.bind();
  } catch (error) {
    if (client === next) pushToast(msg("document-wiring-tine-can-t-save-this-graph", { value1: String(error) }), "error");
    return;
  }
  if (client !== next) return;
  bound = true;
  for (const [name, kinds] of early) if (loadedPage(name) && kinds.length) next.noteEdit(name, [kinds[0], ...kinds.slice(1)]);
  early.clear();
  if (options.refreshLoaded) await refreshLoadedHostPages(next);
  hostChanged();
}

/** After explicit draft adoption, loaded view-only pages also need the new
 * host's text, including conflicts not yet on disk. Temporarily acquire each
 * graph page and await its Open answer, without a publication/conflict barrier.
 * Input was flushed and frozen before the native saved-stop/relaunch. Cost is
 * one Open/Close per loaded graph page, only on this explicit recovery action. */
async function refreshLoadedHostPages(c: HostClient): Promise<void> {
  const names = doc.pages.filter(page => !page.guide && !pageReadOnly(page)).map(page => page.name);
  const releases = names.map(name => c.acquire(name));
  try { await c.drain(names); }
  finally { for (const release of releases) release(); }
}

// The binding's page client and its baseline/tombstone state end with the
// binding (store reset: graph switch, restore); the caller settled or reported
// its input first.
clearOnBindingInvalidated(() => {
  resetResultsEpoch();
  // Its outstanding requests settle unanswered ("rebound"), so no caller of
  // the old graph waits forever (I-20).
  const old = client;
  client = null;
  old?.retire();
  heldRead = null;
  setUnwritten([]);
  bound = false;
  early.clear();
  baseRev.clear();
  typedOn.clear();
  deletedPages.clear();
  transferPages.clear();
  speculation.clear();
  titleIntents.clear();
  landedAliasDrafts.clear();
  landing.clear();
  problemToasts.clear();
  inventoryPending = false;
  pendingNeeds.clear();
  setUnshown(null);
  showing.clear();
  resetRefreshReads();
  hostChanged();
});

/** The last host answer this window consumed (a restore's watermark, S8). */
export function consumedAnswer(): number {
  return host()?.consumed ?? 0;
}

let listening = false;
function listen(): void {
  if (listening) return;
  listening = true;
  void backend().onPageMail((mail: PageMail) => {
    const c = client;
    if (!c) return;
    const finish = mail.page && mail.page.text.kind !== "unchanged" && !mail.answer ? beginResultsChange() : () => {};
    try { c.receive(mail); } finally { finish(); }
    const name = mail.session === c.session ? c.nameOfKey(mail.key) : null;
    if (!name || !mail.answer?.took) return;
    notePublication(mail.key, mail.answer.version);
  });
}

let watching = false;
function watch(): void {
  watchPendingTransitions();
  if (watching) return;
  watching = true;
  createRoot(() => {
    // B-Q2: a block entering editing opens its page; leaving releases it.
    let held: { name: string; client: HostClient; release: () => void } | null = null;
    createEffect(() => {
      hostRevision();
      const ed = editingId();
      const name = ed ? doc.byId[ed]?.page ?? null : null;
      untrack(() => {
        const c = host();
        if (held && held.name === name && held.client === c) return;
        held?.release();
        held = null;
        if (name && c && pageWritable(name)) held = { name, client: c, release: c.acquire(name, { pin: "editor" }) };
      });
    });
    createEffect(on(() => isBlockMoving(), (moving) => { if (!moving) releaseHolds(); }, { defer: true }));
    // A page that loads shows the text the host holds for it before anybody asks.
    createEffect(() => {
      hostRevision();
      if (!unshown()?.size) return;
      for (const { name } of doc.pages) {
        const path = unshownFile(name);
        if (path) untrack(() => void showHeld(name, path));
      }
    });
  });
}

const showing = new Set<string>();
/** Open loaded page `name`, whose file `path` the host holds a text beside: the
 * answer puts that text in the page, which takes input from then on. One the
 * host cannot give now is asked for again. */
async function showHeld(name: string, path: string): Promise<void> {
  const c = host();
  if (!c || showing.has(path)) return;
  showing.add(path);
  const release = c.acquire(name, { at: { path } });
  try {
    await c.whenIdle(name);
    if (!c.isOpen(name)) await new Promise((resolve) => setTimeout(resolve, 1000));
  } finally { showing.delete(path); }
  if (client === c) setUnshown((held) => new Map([...held ?? []].filter(([, file]) => file !== path || !c.isOpen(name))));
  release();
}

let watchingPending = false;
function watchPendingTransitions(): void {
  if (watchingPending) return;
  watchingPending = true;
  createRoot(() => createEffect(on([editingId, () => isBlockMoving(), () => changed("publication"), hostState], deliverPendingChanges, { defer: true })));
}
onGraphRewriteThaw(deliverPendingChanges);

export function deferExternalDelivery(page: string, change: GraphChange, own = false, ui?: ExternalChangeUi): void {
  ensureClient().deferDelivery(page, change, own, ui);
  watchPendingTransitions();
}

/** Call `run` once page `page` is replaceable; replaces an earlier wait with the same `key`. */
export function onHostPageReady(page: string, key: string, run: () => void): () => void {
  watchPendingTransitions();
  return ensureClient().onPageReady(page, key, run);
}

/** Replay every pending external change and load waiter whose page is replaceable now. */
export function deliverPendingChanges(): void {
  if (client) client.drainReady((page) => !graphRewriteFrozen() && reloadDisposition(page) === "reload", replayObservedChange);
}

/** A content hold ended (a move settled, a draft pin released): install the
 * host content it held back where nothing newer exists. */
export function releaseHolds(): void {
  const c = host();
  for (const name of c?.names() ?? []) c!.release(name);
}

// ------------------------------------------------------------------ data revision

const pendingNeeds = new Map<string, number>();

/** Whole-graph views recompute once the host published what it took, after
 * edits go quiet (changeKeys' trailing release). */
function notePublication(key: string, version: number): void {
  pendingNeeds.set(key, Math.max(version, pendingNeeds.get(key) ?? 0));
  setHostRevision(value => value + 1);
  noteOwnPublication();
}
installOwnPublication(() => {
  const c = client;
  if (!c) return null;
  const needs = [...pendingNeeds].map(([need, at]) => ({ key: need, version: at }));
  pendingNeeds.clear();
  return { wait: c.published(needs), current: () => client === c };
}, () => {
  setHostRevision(value => value + 1);
  if (inventoryPending) { inventoryPending = false; bumpPageInventoryRev(); }
});

// ------------------------------------------------------------------ state view

export type ConflictReason = { kind: "disk-changed" | "not-removed"; observedRev?: string | null;
  /** Which two texts the host last compared (`HostClient.comparison`); null when there is no file. */
  comparison: string | null };
/** A page's blocks that lost words to another program just after a save; `answer` puts them back into the page as it is now, or leaves them out. */
export interface Taken { name: string; blocks: string[]; answer(putBack: boolean): Promise<void> }
const [takenList, setTakenList] = createSignal<Taken[]>([]);
/** The pages with such blocks, until the user answers or the session ends. */
export const takenWords = takenList;
async function answerTaken(name: string, putBack: boolean): Promise<void> {
  const answer = await host()?.answerTaken(name, putBack);
  if (answer?.refusal) pushToast(msg("document-wiring-changed-meanwhile-choose-again", { value1: name }), "info");
}

/** "NoFile": the text of a page without one, which waits for the user. */
export type UnsavedState = "Saving" | "Conflict" | "NoFile" | "Not saved";

/** Pages the conflict UI shows: conflicted, once the host reported the
 * conflict's draft custody (§3.3). */
export const conflicts = conflictList;

export function hostState(): number {
  return hostRevision();
}

function hostChanged(): void {
  const c = client;
  const names = c ? c.names() : [];
  const shown = bound && c ? names.filter((name) => c.conflicted(name) && c.notice(name)?.conflictReported) : [];
  const current = conflictList();
  if (shown.length !== current.length || shown.some((name, i) => name !== current[i])) setConflictList(shown);
  const taken = names.map((name) => ({ name, blocks: c!.notice(name)?.taken ?? [], answer: (putBack: boolean) => answerTaken(name, putBack) }))
    .filter(({ blocks }) => blocks.length);
  if (taken.length !== takenList().length || taken.some(({ name, blocks }, i) => name !== takenList()[i].name || blocks !== takenList()[i].blocks)) setTakenList(taken);
  const compared = shown.map((name) => `${name}\u0000${c!.comparison(name)}`).join("\u0001");
  if (compared !== comparisonKey) {
    comparisonKey = compared;
    setComparisonRevision((n) => n + 1);
  }
  const key = names.map((name) => `${name}\u0000${+c!.busy(name)}${+c!.owes(name)}${+c!.conflicted(name)}${+c!.isOpen(name)}${+c!.holdsContent(name)}`)
    .join("\u0001")
    + `\u0002${[...early.keys()].join("\u0001")}`;
  if (key !== stateKey) {
    stateKey = key;
    setHostRevision((n) => n + 1);
  }
  reportProblems(bound ? c : null, bound ? names : []);
  // A sign that is up goes as soon as its text is proved.
  if (untrack(unwritten).length) refreshUnwritten();
}

// ------------------------------------------------------------------ typed, not in the file

/** Text is named after it has waited this long for its file. */
const UNWRITTEN_AFTER_MS = 60_000;
/** The host is asked for proof from this age, so a save that lands is never named. */
const UNWRITTEN_ASK_MS = 45_000;
const UNWRITTEN_TICK_MS = 5_000;

const [unwritten, setUnwritten] = createSignal<Unwritten[]>([], {
  equals: (a, b) => a.length === b.length && a.every((page, i) => page.name === b[i].name && page.since === b[i].since),
});
function refreshUnwritten(): void {
  const c = client;
  setUnwritten(c ? c.unproved.list(UNWRITTEN_AFTER_MS, (key) => c.nameOfKey(key)) : []);
}

let watchers = 0;
let unwrittenTimer: ReturnType<typeof setInterval> | undefined;
/** The session whose already-held text was read. */
let heldRead: number | null = null;

function watchTick(): void {
  const c = host();
  if (c) {
    if (heldRead !== c.session) {
      heldRead = c.session;
      const session = c.session;
      void c.holdUnsaved((path) => loadedPageByPath(path)?.name ?? path).then((read) => {
        if (!read && heldRead === session) heldRead = null;
      });
    }
    c.unproved.refused(untakenTexts());
    c.prove(UNWRITTEN_ASK_MS);
  }
  refreshUnwritten();
}

/** The pages with typed text that is not proved to be in their file after a
 * minute, and since when: the one answer to that question. Kept current while
 * the calling component or root lives, at O(pages with unproved or held text)
 * every few seconds and nothing per key press. */
export function watchUnwritten(): Accessor<Unwritten[]> {
  watchers += 1;
  unwrittenTimer ??= setInterval(watchTick, UNWRITTEN_TICK_MS);
  onCleanup(() => {
    watchers -= 1;
    if (watchers || unwrittenTimer === undefined) return;
    clearInterval(unwrittenTimer);
    unwrittenTimer = undefined;
  });
  return unwritten;
}

export function isDirty(name: string): boolean {
  hostRevision();
  return early.has(name) || !!host()?.isDirty(name);
}

/** What decides whether the window may add to a journal the user is drafting:
 * its loaded instance, the file revision its text stands on, the block being
 * edited there, and `held` when the text is not the user's alone (a conflict or
 * an undelivered outside change). O(1), reactive. */
export function journalDraft(name: string) {
  const edited = editingId();
  return {
    instance: pageInstanceGeneration(name),
    rev: baseRevFor(name) ?? null,
    editing: edited && doc.byId[edited]?.page === name ? edited : null,
    dirty: isDirty(name),
    settling: isSaving(name) || isBlockMoving(name),
    held: isConflicted(name) || !!host()?.holdsContent(name),
  };
}

/** Sent and not yet answered. */
export function isSaving(name: string): boolean {
  hostRevision();
  const c = host();
  return !!c && c.busy(name) && !c.isDirty(name);
}

export function isConflicted(name: string): boolean {
  hostRevision();
  return !!host()?.conflicted(name);
}

/** The page's text is not known to be in its file: typed, sent and not yet answered, or in conflict. Reactive. */
export function hasUnsavedText(name: string): boolean {
  return isDirty(name) || isSaving(name) || isConflicted(name);
}

/** Why `name` is in conflict. For a page in `conflicts` it moves when the host
 * took newer input of the page or saw its file change; a keystroke, or anything
 * on another page, does not move it. O(1). */
export function conflictReason(name: string): ConflictReason | undefined {
  comparisonRevision();
  const c = host();
  if (!c?.conflicted(name)) return undefined;
  const disk = c.disk(name);
  return { kind: c.unremoved(name) ? "not-removed" : "disk-changed", observedRev: disk ? (disk.kind === "no-file" ? null : disk.rev) : undefined, comparison: c.comparison(name) };
}

/** The pages `hostBlocksReload` holds: the working set never evicts them. */
export function unsettledPages(): string[] {
  return [...early.keys(), ...transferPages, ...(host()?.names() ?? [])].filter(hostBlocksReload);
}

/** The window keeps the page's text: typed before the binding, a move's
 * endpoint, unanswered, taken and not yet witnessed published, or conflicted.
 * The working set keeps it (`unsettledPages`) and a reload of it is a conflict. */
export function hostBlocksReload(name: string): boolean {
  const c = host();
  return early.has(name) || transferPages.has(name) || (!!c && (c.busy(name) || c.owes(name) || c.conflicted(name)));
}

/** Resolves true once the window's text of the loaded file `path` is in it (at
 * once when none is on its way), and false when it cannot get there: a conflict
 * or a failed save. Only waits: the text goes when it would have gone anyway. */
export async function whenPublished(path: string): Promise<boolean> {
  const c = host(), name = () => loadedPageByPath(path)?.name;
  const stuck = (page: string) => isConflicted(page) || !!c?.notice(page)?.saveError;
  await new Promise<void>((resolve) => createRoot((dispose) => createEffect(() => {
    hostRevision();
    const page = name();
    if (page && hostBlocksReload(page) && !stuck(page) && (!c || c.busy(page) || !c.owes(page))) return;
    resolve();
    queueMicrotask(dispose);
  })));
  const page = name();
  return !page || !c || !stuck(page) && c.takenPublished(page);
}

/** The host holds the page for this window: its mail is the page's authority. */
export function hostHolds(name: string): boolean {
  const c = host();
  return !!c && (c.isOpen(name) || c.busy(name) || c.conflicted(name));
}

/** Another file wants the name `name`: a page with nothing unsaved is let go. */
export function letGo(name: string): void {
  host()?.letGo(name);
}

/** A Close command for `name` is currently in flight in the page host. */
export function hostClosing(name: string): boolean {
  return !!host()?.isClosing(name);
}

/** "Reload from disk" for a held external change: install what the host holds. */
export function acceptHeldPush(name: string): void {
  host()?.release(name, true);
}

export interface UnsavedEntry {
  name: string;
  state: UnsavedState;
  path: string | null;
  page: PageDto | null;
  listed?: UnsavedPage; // "NoFile": what the answer is for
  /** The texts the page refused, as they were typed: never outline source. */
  refused?: string[];
}

export interface UnsavedReport {
  complete: boolean;
  entries: UnsavedEntry[];
  loadedPages: { name: string; path: string | null; page: PageDto }[];
}

/** Shorter than Rust's PAGE_UNSAVED_BOUND (2500 ms) per R7 so the window
 * degrades cleanly without waiting past the host's own bound. */
const UNSAVED_QUERY_TIMEOUT_MS = 1500;

function localUntakenEntries(c: HostClient | null): UnsavedEntry[] {
  const names = new Set([
    ...early.keys(),
    ...(c ? c.names().filter((name) => c.isDirty(name)) : []),
  ]);
  return [...names].map((name) => ({
    name,
    state: "Not saved" as const,
    path: loadedPage(name)?.id ?? c?.pathOf(name) ?? null,
    page: pageToDto(name),
  }));
}

function loadedFallbackPages(entries: readonly UnsavedEntry[]): { name: string; path: string | null; page: PageDto }[] {
  const listed = new Set(entries.map((entry) => entry.name));
  const fallback: { name: string; path: string | null; page: PageDto }[] = [];
  for (const page of doc.pages) {
    if (listed.has(page.name) || page.guide || pageReadOnly(page)) continue;
    const dto = pageToDto(page.name);
    if (dto) fallback.push({ name: page.name, path: page.id ?? null, page: dto });
  }
  return fallback;
}

/** Single host-authoritative unsaved query (GH #540, Quint unsaved_ipc_failure):
 * snapshots strictly untaken local edits before awaiting `page_unsaved`, merges
 * with host truth (including unopened recovered drafts), discards retired-binding
 * replies, and on IPC failure returns `{ complete: false }` with local untaken
 * edits plus loaded pages as copyable fallbacks (never caching stale answers).
 * An entry lists the text its page refused, by file: two files can have one name. O(pages + texts). */
export async function readUnsavedReport(): Promise<UnsavedReport> {
  const report = await savedReport();
  const listed = new Map(report.entries.flatMap((entry) => [[entry.name, entry], [entry.path ?? entry.name, entry]]));
  for (const { page: name, text } of untakenTexts()) {
    let entry = listed.get(loadedPage(name)?.id ?? name);
    if (!entry) {
      report.entries.push(entry = { name, state: "Not saved", path: loadedPage(name)?.id ?? null, page: null });
      listed.set(entry.path ?? name, entry);
    }
    if (entry.state === "Saving") entry.state = "Not saved"; // an older edit is being saved, not this text
    (entry.refused ??= []).push(text);
  }
  return report;
}

async function savedReport(): Promise<UnsavedReport> {
  const c = host();
  const binding = captureBinding();
  const preUntaken = localUntakenEntries(c);
  if (!c) {
    return { complete: false, entries: preUntaken, loadedPages: loadedFallbackPages(preUntaken) };
  }
  const hostPages = await c.unsaved(UNSAVED_QUERY_TIMEOUT_MS);
  if (!hostPages || host() !== c || !bindingCurrent(binding)) {
    const nowUntaken = localUntakenEntries(host());
    return { complete: false, entries: nowUntaken, loadedPages: loadedFallbackPages(nowUntaken) };
  }
  const byKey = new Map<string, UnsavedEntry>();
  const listedNames = new Set<string>();
  const untaken = [...preUntaken, ...localUntakenEntries(c)], untakenNames = new Set(untaken.map((local) => local.name));
  for (const h of hostPages) {
    const mine = c.nameOfKey(h.key) ?? loadedPageByPath(h.path)?.name /* of that very file */, name = mine ?? h.page?.name ?? h.path;
    // Input the host has not taken is not being saved, whatever older text it is saving.
    const state: UnsavedState = h.conflict ? h.page ? "NoFile" : "Conflict" : h.failing || untakenNames.has(mine ?? "") ? "Not saved" : "Saving";
    // The panel offers `page` as the draft: a copy only read from the file is not one.
    byKey.set(h.key, state === "NoFile" ? { name, state, path: h.path, page: h.page, listed: h }
      : { name, state, path: h.path, page: mine && (hostHolds(mine) || hostBlocksReload(mine)) ? pageToDto(mine) : h.page });
    if (mine) listedNames.add(mine);
  }
  for (const local of untaken) {
    if (listedNames.has(local.name)) continue;
    const key = c.keyOf(local.name) ?? local.path ?? local.name;
    if (byKey.has(key)) continue;
    byKey.set(key, local);
    listedNames.add(local.name);
  }
  return { complete: true, entries: [...byKey.values()], loadedPages: [] };
}

// ------------------------------------------------------------------ problems

const problemToasts = new Map<string, { said: string; id: number }>();
const SILENT = new Set(["not-admitted", "alias", "stale", "not-held", "not-open", "endpoint-busy", "rebound"]);

/** R-CREATE-UNREADABLE-OWNER (docs/storage-contract.md): the host refused to
 * create `name` because a file it cannot read may already be that page. */
function unreadableOwnerMessage(name: string, owner: string | undefined) {
  return msg("document-create-unreadable", { name, owner: owner ?? "", hasOwner: owner == null ? 0 : 1 });
}

function refusalMessage(name: string, refusal: PageRefusal | AliasOpenRefusal | string): import("../../i18n").Msg | null {
  if (typeof refusal === "string") {
    if (refusal === "read-failed") return msg("document-read-refused", { name });
    if (refusal === "draft-failed") return msg("document-draft-refused", { name });
    return null;
  }
  switch (refusal.reason) {
    case "invalid-target":
    case "read-only":
    case "failed":
      return msg("document-save-refused", { name, detail: refusal.message });
    case "twin":
      return msg("document-save-twin", { name, existing: refusal.existing });
    case "day-files":
      return msg("document-save-day-files", { name, files: refusal.files.join(", ") });
    case "undecodable":
      return msg("document-save-undecodable", { name });
    case "unreadable-owner":
      return unreadableOwnerMessage(name, refusal.file);
    default:
      return null;
  }
}

/** ` (<platform step>, os error <n>)` for a failed save's toast, when the
 * host named them (GH #538, #590: `io:InvalidInput` alone could not tell an
 * Android no-replace-rename refusal from a failed temporary-file write). */
function saveStep(notice: MailNotice): string {
  const parts = [notice.operation, notice.osError === null ? null : `os error ${notice.osError}`]
    .filter((part): part is string => !!part);
  return parts.length ? ` (${parts.join(", ")})` : "";
}

/** One sticky toast per page while its host refusal or notice stands (GH #540). */
function reportProblems(c: HostClient | null, names: string[]): void {
  const seen = new Set<string>();
  for (const name of names) {
    const refusal = c!.refusal(name);
    const notice = c!.notice(name);
    const text = (notice?.operation === "GraphRootMoved"
      ? notice.draftError ? msg("root-moved-draft-error") : msg("root-moved-notice") : null)
      ?? (refusal && !(typeof refusal === "object" ? SILENT.has(refusal.reason) : SILENT.has(refusal))
      ? refusalMessage(name, refusal) : null)
      ?? (notice?.twin ? msg("document-save-twin", { name, existing: notice.twin }) : null)
      ?? (notice?.saveError ? msg("document-save-retrying", { name, step: saveStep(notice) }) : null)
      ?? (notice?.dropped ? msg("document-operation-unrecorded", { name }) : null)
      ?? (notice?.draftError ? msg("document-draft-unwritten", { name }) : null);
    if (!text) continue;
    seen.add(name);
    const shown = problemToasts.get(name);
    const key = JSON.stringify(text);
    if (shown?.said === key) continue;
    if (shown) dismissToast(shown.id);
    problemToasts.set(name, { said: key, id: pushToast(text, "error",
      { sticky: true, action: { label: msg("document-review-unsaved"), run: () => openUnsavedRecovery() } }) });
  }
  for (const [name, shown] of [...problemToasts]) {
    if (seen.has(name)) continue;
    dismissToast(shown.id);
    problemToasts.delete(name);
  }
}

// ------------------------------------------------------------------ edits

/** The dirty funnel: every programmatic page mutation, with its edit kinds. */
export function markDirty(name: SlotName, kinds: EditKind | EditKinds): void {
  const page = loadedPage(name);
  if (!page || pageReadOnly(page) || page.guide || deletedPages.has(name)) return;
  notifyDocumentChange({ kind: "input", page: name });
  const c = host();
  if (!c) {
    // Typed before the binding: recorded now, so the sign covers a bind that never comes.
    ensureClient().unproved.edited(name, 0);
    const pending = early.get(name) ?? [];
    for (const kind of typeof kinds === "string" ? [kinds] : kinds) if (!pending.includes(kind)) pending.push(kind);
    early.set(name, pending);
    hostChanged();
    return;
  }
  c.noteEdit(name, kinds);
}

/** Only explicit edits to the page's own title read the file's effective name
 * once that title is removed; ordinary saves stay page-bounded. */
export function noteTitleIdentityIntent(name: string): void {
  titleIntents.add(name);
}

/** After the host took a text: a changed `title::` renames the loaded page
 * (navigation, working set, client) by its exact file. */
async function settleTitleIdentity(name: string, path: string, dto: PageDto): Promise<void> {
  if (dto.kind !== "page") return;
  const c = host();
  const generation = pageInstanceGeneration(name);
  let effective = pagePropertyEntries(dto.pre_block, dto.format === "org" ? "org" : "md")
    .find((entry) => propertyKeyIdentities([entry.key])[0] === "title")?.value;
  if (!effective && titleIntents.has(name) && c) {
    if (!await settle(c, [name])) return;
    try {
      const read = await readOwned(bindingOwner(), backend().getPageByPath(path));
      if (read.kind === "stale") return;
      effective = read.value?.name;
    } catch (error) {
      pushToast(msg("document-wiring-saved-the-page-but-could-not-refresh-its-title", { value1: String(error) }), "error");
      return;
    }
  }
  if (host() !== c || pageInstanceGeneration(name) !== generation || loadedPage(name)?.id !== path) return;
  if (effective && effective !== name && !rekeyPageIdentityByPath(path, effective, true)) {
    pushToastUnique(msg("document-wiring-saved-the-title-but-its-page-identity-could-not-be"), "error");
    return;
  }
  titleIntents.delete(name);
}

/** A title-identity rename moved the loaded instance to `newName`. */
export function rekeyPage(oldName: string, newName: string): void {
  client?.rekey(oldName, newName);
  rekeyPageInstance(oldName, newName);
  const rev = baseRev.get(oldName);
  baseRev.delete(oldName);
  if (rev !== undefined) baseRev.set(newName, rev);
  const text = typedOn.get(oldName);
  typedOn.delete(oldName);
  if (text) typedOn.set(newName, text);
  const pending = early.get(oldName);
  early.delete(oldName);
  if (pending) early.set(newName, pending);
  if (titleIntents.delete(oldName)) titleIntents.add(newName);
}

/** The page's text was replaced from a file read (load or reload). */
export function setBaseText(text: PageDto): void {
  baseRev.set(text.name, text.rev ?? null);
  typedOn.set(text.name, text);
}

export function baseRevFor(name: string): string | null | undefined {
  return baseRev.get(name);
}

export function untombstone(name: string): void {
  if (deletedPages.delete(name)) setHostRevision((n) => n + 1);
}

/** The page's loaded text leaves the working set (eviction, forget). */
export function forgetSaveState(name: string): void {
  baseRev.delete(name);
  typedOn.delete(name);
  early.delete(name);
  titleIntents.delete(name);
  landedAliasDrafts.delete(name);
}

/** A multi-page transfer is running: undo and redo wait (they would replay
 * over text the host holds apart from the display). */
export function transferInProgress(): boolean {
  hostRevision();
  return transferPages.size > 0;
}

const frozenPageReads = new WeakMap<object, { name: string; value: () => boolean }>();
/** A page whose input is frozen for a transition (a delete, transfer or
 * freeze), or until it shows the text the host holds for it.
 * Loaded pages share one boolean derivation: save-status changes cannot wake
 * every row's write gate. O(1); the page's removal/replacement disposes it. */
export function pageFrozen(name: string): boolean {
  const read = () => {
    hostRevision();
    return deletedPages.has(name) || transferPages.has(name) || !!client?.isFrozen(name) || unshownFile(name) !== undefined;
  };
  const page = loadedPage(name);
  if (!page) return read();
  let frozen = frozenPageReads.get(page);
  if (!frozen || frozen.name !== name) {
    const entry = { name, value: () => false };
    entry.value = createRoot(dispose => {
      const [value, publish] = createSignal(false);
      createComputed(() => {
        if (loadedPage(name) !== page) {
          if (frozenPageReads.get(page) === entry) frozenPageReads.delete(page);
          dispose(); return;
        }
        publish(read());
      });
      return () => { publish(untrack(read)); return value(); };
    }, null);
    frozenPageReads.set(page, frozen = entry);
  }
  return frozen.value();
}

/** The page's header cannot be written, so the page has no text to send: say why. */
function sayWhyNoText(name: string): void {
  const header = loadedPage(name)?.roots[0];
  if (header) reportInvalidPageHeaderOnExit(header);
}

export function refuseConflictedMove(pages: Iterable<string>): boolean {
  for (const name of pages) {
    if (isConflicted(name)) {
      pushToast(msg("document-wiring-resolve-the-conflict-on-first", { value1: name }), "error");
      return true;
    }
    if (host() && !pageToDto(name)) {
      sayWhyNoText(name);
      return true;
    }
  }
  return false;
}

// ------------------------------------------------------------------ barriers

/** Watch whether Tine's own save writes a version of `name` that held the blocks
 * `ids` (`HostClient.watchBlocks`). Null when no client is bound. */
export function watchCapture(name: SlotName, ids: readonly string[]): BlockWatch | null {
  return host()?.watchBlocks(name, ids) ?? null;
}

/** Send the page's input and wait until the host published it (`settle`). */
export async function flushPage(name: SlotName): Promise<boolean> {
  const c = host();
  if (!c) return !early.has(name);
  return settle(c, [name], { noConflict: true });
}

const FLUSH_ALL = { assets: true, noConflict: true } as const;

/** Every page's input and the tracked asset writes, published (switch, restore, print). */
export async function flushAll(): Promise<boolean> {
  return await flushAllUnsettled(false) === null;
}

/** `flushAll`'s barrier with its reason (a graph switch names what it refused
 * for): null when everything published, else why not. Edits typed before any
 * client bound wait for one (unbound). Text its page refused (`untakenTexts`) is
 * in no save, so its files are stuck. `departure`: the caller is leaving this
 * graph for another (`SettleOptions.departure`). */
export async function flushAllUnsettled(departure: boolean): Promise<Unsettled | null> {
  const c = host();
  const why = c ? await unsettled(c, "all", departure ? { ...FLUSH_ALL, departure } : FLUSH_ALL)
    : early.size === 0 ? null : UNBOUND;
  if (why && why.kind !== "stuck") return why;
  const files = new Set([...(why?.files ?? []), ...untakenTexts().map(({ page }) => loadedPage(page)?.id ?? page)]);
  return files.size ? { kind: "stuck", files: [...files] } : why;
}

/** A block reference's target (§8, Q2): published bytes that contain `witness`. */
export async function settleWithWitness(name: string, witness: string): Promise<boolean> {
  const c = host();
  return !!c && settle(c, [name], { noConflict: true, witness });
}

/** Rename's drain (S6): every page whose input is not published after it. */
export async function unpublishedPages(): ReturnType<typeof unpublishedAfterDrain> {
  const c = host();
  if (!c) return [...early.keys()].map((name) => ({ key: null, name, state: "unsent" as const, conflict: false }));
  return unpublishedAfterDrain(c);
}

/** Stamp a cut source with its host page and this session (R7). */
export function stampCutSource(source: ClipboardSourcePage): ClipboardSourcePage {
  const c = host();
  return c ? c.stampCutSources([source])[0] : source;
}

/** Retire every page a cut touched, against the exact instances the grant names. */
export async function flushCutSourcePages(sources: readonly ClipboardSourcePage[]): Promise<boolean> {
  const c = host();
  const stamped = sources as readonly HostCutSource[];
  if (!c || !c.cutSourcesUsable(stamped)) return false;
  return await settle(c, stamped.map((source) => source.name)) && c.cutSourcesUsable(stamped);
}

/** Final synchronous retirement check immediately before identity insertion. */
export function cutSourcePagesRetired(sources: readonly ClipboardSourcePage[]): boolean {
  const c = host();
  return !!c && c.cutSourcesRetired(sources as readonly HostCutSource[]);
}

// ------------------------------------------------------------------ conflicts (§9)

/** Keep mine: send the text on the disk state the conflict showed. Take disk:
 * give up the text as it is now and install the host's. Text typed while an
 * earlier request is still unanswered refuses that: all of it stays, and the
 * user is asked to choose again. */
export async function resolveConflict(name: string, choice: "mine" | "disk"): Promise<boolean> {
  const c = host();
  if (!c?.conflicted(name)) return false;
  const chooseAgain = () => {
    pushToast(msg("document-wiring-changed-meanwhile-choose-again", { value1: name }), "info");
    return false;
  };
  if (choice === "disk") {
    const given = await c.discard(name);
    return given === "review-stale" || given.refusal === "stale" ? chooseAgain() : given.refusal === null;
  }
  const disk = c.disk(name);
  const ticket = disk && c.reviewTicket(name, disk.kind === "no-file" ? "absent" : disk.rev);
  const text = projectPage(name);
  if (!text) sayWhyNoText(name);
  if (!ticket || !text) return false;
  const answer = await c.submitReviewed(ticket, async () => text.dto, text.fold);
  // Taken over a file that had changed again: the host kept both, nothing was decided.
  if (answer === "review-stale" || (answer.took && c.conflicted(name))) return chooseAgain();
  if (!answer.took) pushToast(msg("document-wiring-couldn-t-overwrite", { value1: name }), "error");
  return answer.took;
}

/** The user's answer for a listed text without a file, opened here or not: it becomes that page (`keep`), or it is
 * given up. When the file or the text is no longer as listed, nothing is decided, and the list shows how it is now. */
export async function decideWithoutFile({ name, listed }: UnsavedEntry, keep: boolean): Promise<void> {
  const c = host(), refusal = listed && (await c?.decide(listed, keep))?.refusal;
  const why = refusal && refusalMessage(name, refusal), say = (text: Msg) => pushToast(text, "error");
  // An open page says such a refusal itself (`reportProblems`).
  if (refusal && !(why && c?.refusal(name) === refusal)) say(why || msg("document-wiring-changed-meanwhile-choose-again", { value1: name }));
}

/** The live-conflict draft of `name`: its text and its exact loaded instance. None when the
 * file was deleted on disk: there is no file to review against or open, so the
 * conflict bar's whole-page choices resolve it (GH #541). */
export function liveConflictDraft(name: string): { page: PageDto; generation: number } | null {
  if (!isConflicted(name) || host()?.disk(name)?.kind === "no-file") return null;
  const page = pageToDto(name), generation = pageInstanceGeneration(name);
  return page && generation !== null ? { page, generation } : null;
}

/** True when two drafts carry the same editable content and identity. */
export function sameLiveDraft(a: PageDto, b: PageDto): boolean {
  const key = (p: PageDto) => JSON.stringify([p.name, p.kind, p.title, p.pre_block, p.blocks, p.format ?? "md"]);
  return key(a) === key(b);
}

/** Apply a reviewed Concord merge (S7): the read-only native merge produces the
 * text, and the client submits it on the reviewed disk state only if no input
 * arrived since the review. "kept": newer input stays, the user reviews again.
 * "saving": the host took the resolution, but its publication is not proved yet. */
export async function applyLiveResolution(name: string, generation: number, reviewed: PageDto, path: string,
  conflictRev: string, mergeBaseRev: string | undefined, decisions: Record<string, MergeDecision>,
  preChoice: "mine" | "theirs" | "union"): Promise<"installed" | "saving" | "kept" | "gone"> {
  const c = host();
  const now = projectPage(name);
  if (!c || pageInstanceGeneration(name) !== generation || !now || !sameLiveDraft(now.dto, reviewed)) return "kept";
  const ticket = c.reviewTicket(name, conflictRev);
  if (!ticket) return "gone";
  // "theirs" takes the file's pre-block: equal text there is not this draft's fold.
  const answer = await c.submitReviewed(ticket,
    () => backend().mergeLiveConflict(path, reviewed, conflictRev, mergeBaseRev, decisions, preChoice),
    preChoice === "theirs" ? null : now.fold);
  if (answer === "review-stale") return "kept";
  if (!answer.took) return "gone";
  // Taken: the page now holds the resolution. A false barrier only means its
  // publication is not proved yet (a save backoff, REVIEW-3b-P2b F2).
  return await settle(c, [name]) ? "installed" : "saving";
}

/** The reviewed disk state as a token ("absent" is a proved missing file). */
export { reviewedDiskToken };

// ------------------------------------------------------------------ creation

export type CreatePageRefusalReason =
  | "name-mismatch" | "page-conflicted" | "page-dirty" | "page-saving" | "stale-binding" | "alias" | "graph-changed" | "graph-rewrite";

/** Local precondition refusal. The `conflict` error family is reserved for a
 * file that exists (or changed) on disk. */
export class CreatePageRefusal extends Error {
  constructor(readonly reason: CreatePageRefusalReason) {
    super(`create-page:${reason}`);
    this.name = "CreatePageRefusal";
  }
}

/** Write a newly authored page through the host and wait until it is published;
 * returns the host's exact file key and its published revision when held. `baseRev`
 * names the file revision the text was authored on; without it an existing
 * file is a `conflict` and nothing is written. `bindingGeneration` refuses a
 * text authored for another graph binding. */
export async function createPage(name: string, dto: PageDto,
  options: { baseRev?: string | null; bindingGeneration?: number; at?: { path: string; day?: number };
    refusedNow?: () => CreatePageRefusalReason | null; requireExpected?: boolean } = {}): Promise<{ key: string; rev: string | null }> {
  if (graphRewriteFrozen()) throw new CreatePageRefusal("graph-rewrite");
  if (dto.name !== name) throw new CreatePageRefusal("name-mismatch");
  if (isConflicted(name)) throw new CreatePageRefusal("page-conflicted");
  if (isDirty(name)) throw new CreatePageRefusal("page-dirty");
  if (isSaving(name)) throw new CreatePageRefusal("page-saving");
  if (options.bindingGeneration !== undefined && options.bindingGeneration !== captureBinding().backendGeneration)
    throw new CreatePageRefusal("stale-binding");
  const c = host();
  if (!c) throw new CreatePageRefusal("graph-changed");
  const generation = pageInstanceGeneration(name);
  untombstone(name);
  const expected: DiskToken | undefined = options.baseRev ? { kind: "file", rev: options.baseRev } : undefined;
  let localRefusal: CreatePageRefusalReason | null = null;
  const finish = beginResultsChange();
  let created: Awaited<ReturnType<HostClient["createPage"]>>;
  try { created = await c.createPage(name, dto, { kinds: [expected ? "replace-page" : "create-page"], expected, at: options.at,
    requireExpected: options.requireExpected,
    refusedNow: () => (localRefusal = graphRewriteFrozen() ? "graph-rewrite" : (options.refusedNow?.() ?? null)) }); }
  finally { finish(); }
  if (host() !== c) throw new CreatePageRefusal("graph-changed");
  if (created.kind === "exists") throw new Error("conflict");
  if (created.kind === "unpublished") throw new Error(`Couldn't save “${name}” to disk.`);
  if (created.kind === "refused") {
    if (localRefusal) throw new CreatePageRefusal(localRefusal);
    const refusal = created.refusal;
    if (typeof refusal === "object" && refusal?.reason === "alias") throw new CreatePageRefusal("alias");
    const message = refusal ? refusalMessage(name, refusal) : null;
    throw new Error(refusal ? (message ? renderEnglish(message) : (typeof refusal === "string" ? refusal : refusal.reason))
      : `Couldn't save “${name}”.`);
  }
  if (pageInstanceGeneration(name) === generation && loadedPage(name) && !loadedPage(name)!.id) setPageId(name, created.path);
  // Readers follow the create's precise publication summary through the
  // host-mail data revision, as for any save (D-20261102-PERF row 3).
  bumpPageInventoryRev();
  return { key: created.key, rev: baseRev.get(name) ?? null };
}

/** Whether `error` is `createPage`'s "the file exists or changed on disk". */
export function isCreateConflict(error: unknown): boolean {
  return errorFamily(error) === "conflict";
}

// ------------------------------------------------------------------ deletion (§12, D4)

const DELETE_DRAIN_TIMEOUT_MS = 5_000;

function deleteWithUnsavedInput(name: string) {
  return msg("page-write-unsaved", {
    page: name, operation: "delete", scope: "page", location: "here", mentions: 0, from: "",
  });
}

async function drainForDelete(c: HostClient, name: string): Promise<boolean> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      c.drain([name]).then(() => true),
      new Promise<boolean>(resolve => { timer = setTimeout(() => resolve(false), DELETE_DRAIN_TIMEOUT_MS); }),
    ]);
  } finally { clearTimeout(timer); }
}

/** Delete through the host: ordinary input is published first; conflicted
 * input stays until Applied, with a native recovery copy before admission. The host
 * waits for the deletion to publish (Finding B), so only `applied` means the
 * file is gone; `pending`, `uncertain` and `superseded` keep the page and say
 * why. The backend rejects twins and a change to the expected `path` (null
 * for no file). The caller can report the rejection (I-9). With
 * `file`, the host deletes exactly `path` at the revision this window holds once
 * its own input has published (GH #978); a twin does not refuse it. */
export async function deletePageOnDisk(name: string, kind: PageKind, path: string | null, reportFailure?: (reason: UiText) => void, file = false): Promise<boolean> {
  const c = host();
  const refuseInput = (reason: Msg): false => {
    if (reportFailure) reportFailure(reason);
    else if (c && host() === c) pushToast(reason, "error");
    return false;
  };
  const conflicted = !!c?.conflicted(name);
  if (!c || (!conflicted && !await settle(c, [name], { noConflict: true }))) {
    return refuseInput(c ? deleteWithUnsavedInput(name) : msg("delete-reason-no-host"));
  }
  const owner = bindingOwner();
  deletedPages.add(name);
  setHostRevision((n) => n + 1);
  const finish = beginResultsChange();
  let operation: PageOperation;
  try {
    // Freeze input before draining. A conflict cannot publish, but every local
    // submit must be answered before the native boundary snapshots its buffer.
    const drained = (!conflicted || await drainForDelete(c, name)) && !c.retired && !c.busy(name);
    if (!drained || host() !== c || !owner()) {
      if (host() === c) untombstone(name);
      return refuseInput(deleteWithUnsavedInput(name));
    }
    // A stale delete command deleted nothing the window can count on.
    // The revision is read per attempt: the settle above published own input.
    const exact = () => {
      const rev = baseRev.get(name);
      return path && rev ? backend().pageDeleteFile(c.session, path, rev) : Promise.resolve("refused" as const);
    };
    const remove = () => writeOwned(owner, file ? exact() : backend().pageDelete(c.session, name, kind, path))
      .then((done) => done.kind === "current" ? done.value : "refused" as const);
    operation = await remove();
    // The host is still answering this page: once it is clean, once more.
    if (operation === "waiting" && await settle(c, [name])) operation = await remove();
  } catch (error) {
    if (host() === c) untombstone(name);
    throw error;
  } finally { finish(); }
  if (operation === "applied") {
    if (conflicted && host() === c) await c.discard(name);
    c.unproved.forget(name, c.keyOf(name));
    return true;
  }
  if (host() === c) untombstone(name);
  const why = {
    waiting: msg("page-write-busy", { operation: "delete", scope: "page", page: name }),
    pending: msg("delete-reason-pending", { name }),
    uncertain: msg("delete-reason-uncertain", { name }),
    superseded: msg("delete-reason-superseded", { name }),
    "read-only": msg("delete-reason-read-only"),
    "no-owner-lock": msg("delete-reason-owner-lock"),
    refused: msg("delete-reason-refused"),
    stale: msg("delete-reason-target"),
  }[operation];
  if (reportFailure) reportFailure(why);
  else if (operation !== "refused" && operation !== "stale") pushToast(why, "info");
  return false;
}

// ------------------------------------------------------------------ transfers (§8)

type TransferEdge = readonly [source: string, destination: string];
export type TransferResult = false | { receiver: (PublishedNeed & { publishedPath: () => Promise<string | null> }) | null };
const transferRollbacks = new WeakMap<ReadonlyMap<string, PageDto>, () => void>();

/** The texts of `names` right before a multi-page edit (next to its undo snapshot). */
export function capturePages(names: Iterable<string>): Map<string, PageDto> {
  const before = new Map<string, PageDto>();
  const pages = [...new Set(names)];
  transferRollbacks.set(before, captureTransferRollback(pages));
  for (const name of pages) {
    const dto = pageToDto(name);
    if (dto) before.set(name, dto);
  }
  return before;
}

/** Persist a multi-page edit already applied to the document. Pages with no
 * transfer are ordinary edits; transfer endpoints run as a planned sequence of
 * host moves (freeze, drain, plan, run), the display showing the edit while the
 * host's text is held apart. A refusal stops it: completed steps stand and each
 * endpoint shows the host's latest text (its undo is dropped). Success reports
 * the last receiver the host accepted into crash-safe custody. Its publication
 * wait is optional and bound to that host and version. With no transfer
 * endpoints, success carries no receiver and ordinary edits are marked dirty. */
export function persistTransfer(before: ReadonlyMap<string, PageDto>, kinds: EditKind | EditKinds,
  edges: readonly TransferEdge[] = []): Promise<TransferResult> {
  const seen = new Set<string>();
  const moves = edges.filter(([source, destination]) => {
    const key = JSON.stringify([source, destination]);
    if (source === destination || seen.has(key) || !before.has(source) || !before.has(destination)
      || !pageWritable(source) || !pageWritable(destination)) return false;
    seen.add(key);
    return true;
  });
  const endpoints = [...new Set(moves.flat())];
  const after = new Map<string, PageDto | null>(), folds = new Map<string, Fold | null>();
  for (const name of endpoints) {
    const text = projectPage(name);
    after.set(name, text?.dto ?? null);
    folds.set(name, text?.fold ?? null);
  }
  const c = host();
  // No page host (startup before the bind finishes, or a failed bind): a block
  // moving between pages needs the host's planned sequence, so the move is
  // refused and restored like an endpoint the host cannot take (L2-14). The
  // check reads the edges as given: filtering drops an endpoint that could not
  // be captured (an unfinished page header), and that move must refuse too.
  // Edits with no block moving between pages stay ordinary dirty pages, noted
  // and saved at bind like any edit made before it.
  const cannotRun = c ? edges.some(([a, b]) => !before.has(a) || !before.has(b)) || [...after.values()].some(dto => !dto)
    : edges.some(([a, b]) => a !== b);
  if (cannotRun) {
    const rollback = transferRollbacks.get(before);
    if (rollback) rollback();
    else for (const [name, dto] of before) installWindowText(name, dto);
    // Selection edits and undo/redo also reach this boundary without preflight.
    if (!refuseConflictedMove(new Set(edges.flat()))) pushToast(msg("document-transfer-rolled-back"), "error");
    return Promise.resolve(false);
  }
  for (const name of before.keys()) if (!c || !after.has(name)) markDirty(name, kinds);
  if (!c || !endpoints.length) return Promise.resolve({ receiver: null });
  const list: EditKinds = typeof kinds === "string" ? [kinds] : kinds;
  return transfer(c, endpoints, before, after as Map<string, PageDto>, folds, moves, list);
}

async function transfer(c: HostClient, endpoints: string[], before: ReadonlyMap<string, PageDto>,
  after: ReadonlyMap<string, PageDto>, folds: ReadonlyMap<string, Fold | null>, moves: readonly TransferEdge[],
  kinds: EditKinds): Promise<TransferResult> {
  const session = c.session;
  for (const name of endpoints) {
    transferPages.add(name);
    speculation.set(name, before.get(name)!);
  }
  setHostRevision((n) => n + 1);
  let planned = true;
  let outcome;
  try {
    outcome = await runSequence(c, endpoints, (drained) => {
      const steps = endpoints.every((name) => sameText(drained.get(name)!, before.get(name)!))
        ? planSteps(endpoints, before, after, moves, folds) : null;
      planned = !!steps;
      return steps ?? [];
    }, kinds);
  } finally {
    const held = endpoints.map((name) => [name, speculation.get(name)!] as const);
    for (const name of endpoints) {
      transferPages.delete(name);
      speculation.delete(name);
    }
    // The host's text is the page's text: on success it is the edit itself
    // (compared by block identity, so a successful transfer keeps its nodes).
    for (const [name, text] of held) {
      const shown = client === c && loadedPage(name) ? pageToDto(name) : undefined;
      // A text the move did not begin with holds another program's change.
      if (shown !== undefined && !(shown && sameText(shown, text))) (sameText(text, before.get(name)!) ? installWindowText : installPageContent)(name, text);
    }
    setHostRevision((n) => n + 1);
    // The endpoints take input again: the storage A/B's `unfreeze` (bench only).
    benchEvent("unfreeze");
  }
  if (outcome.ok && planned) {
    const { receiver } = outcome;
    return { receiver: receiver && {
      ...receiver,
      publishedPath: () => c.session === session ? c.publishedPath(receiver) : Promise.resolve(null),
    } };
  }
  const pages = outcome.ok ? endpoints : outcome.pages;
  pushToast(msg("document-move-incomplete", { completed: outcome.completed, pages: pages.join("”, “") }), "error");
  return false;
}

function sameText(a: PageDto, b: PageDto): boolean {
  const shape = (blocks: BlockDto[]): unknown => blocks.map((block) => [block.id, block.raw, block.collapsed, shape(block.children)]);
  return a.pre_block === b.pre_block && JSON.stringify(shape(a.blocks)) === JSON.stringify(shape(b.blocks));
}

// ------------------------------------------------------------------ alias drafts (§8)

let aliasDraftRouteHandler: ((name: string, kind: PageKind) => void) | null = null;
export function installAliasDraftRouteHandler(handler: (name: string, kind: PageKind) => void): void {
  aliasDraftRouteHandler = handler;
}

function queueAliasLanding(name: string, owners: string[]): void {
  const c = host();
  const owner = ownerFileOf({ kind: "alias", owners });
  if (!c || !owner || landing.has(name) || !loadedPage(name) || !c.isDirty(name)) return;
  landing.add(name);
  void landAliasDraft(c, name, owner).finally(() => landing.delete(name));
}

/** A page with no file whose name became an alias: its text belongs to the
 * owner. The owner's live text gets the draft (or has its landed copy
 * replaced), then the draft leaves for the owner's route. */
async function landAliasDraft(c: HostClient, name: string, ownerPath: string): Promise<void> {
  const generation = pageInstanceGeneration(name);
  let owned;
  try { owned = await admitRead(bindingOwner(() => host() === c), () => backend().getPageByPath(ownerPath), dto => [name, ...(dto ? [dto.name] : [])], dto => {
    if (!dto || dto.read_only || dto.guide) return null;
    const refused = ensurePageLoaded(dto, true);
    if (refused) { reportPageLoadRefusal(refused); return null; }
    return dto;
  }); }
  catch {
    // The draft stays in the editor, unsaved and listed; say why it did not move.
    pushToast(msg("document-wiring-couldn-t-read-the-page-is-an-alias-of-its", { value1: ownerPath, value2: name }), "error");
    return;
  }
  const read = owned.kind === "current" ? owned.value : null;
  if (!read || read.read_only || read.guide || host() !== c) return;
  const owner = read.name;
  const release = c.acquire(owner, { pin: true });
  try {
    await c.drain([owner]);
    const draft = pageToDto(name);
    const ownerText = c.doc.project(owner)?.dto;
    if (!draft || !ownerText || host() !== c || pageInstanceGeneration(name) !== generation
      || !c.isOpen(owner) || c.busy(owner) || c.conflicted(owner)) return;
    // An editor open on the owner may hold input not yet in the store:
    // replacing the owner's text under it would drop that input. The draft
    // stays; its next edit lands again (P9).
    const editing = editingId();
    if (editing && doc.byId[editing]?.page === owner) return;
    const landed = landedAliasDrafts.get(name);
    const text = landed && landed.generation === generation
      ? landed.owner === ownerPath ? replaceLandedAliasDraft(ownerText, landed.blocks, draft) : null
      : appendAliasDraft(ownerText, draft);
    if (!text) {
      pushToast(msg("document-wiring-changed-since-was-added-to-it-copy-the-rest-of", { value1: owner, value2: name, value3: name }), "error");
      return;
    }
    installWindowText(owner, text);
    // The owner now holds this copy even if its submission or publication
    // fails. Keep the draft recoverable; a retry replaces this exact copy.
    landedAliasDrafts.set(name, { owner: ownerPath, blocks: aliasDraftBlocks(draft), generation });
    c.noteEdit(owner, ["insert-blocks"]);
    if (!await settle(c, [owner])) return;
    const now = pageToDto(name);
    if (!now || !sameLiveDraft(now, draft) || host() !== c) return;
    landedAliasDrafts.delete(name);
    c.forget(name);
    forgetPage(name);
    aliasDraftRouteHandler?.(owner, read.kind);
    pushToast(msg("document-wiring-moved-into-its-alias-owner", { value1: name, value2: owner }), "info");
    bumpPageInventoryRev();
  } finally {
    release();
  }
}

// The command line's writes through this graph's owner (CLI slice 2,
// `src-tauri/src/owner/window.rs`). Before a write reads a page, the owner
// asks the window to save the text typed on it: the host only sees input the
// window has submitted, and typing is debounced. The window runs its page
// barrier and answers whether that text is saved.

/** Answer the owner's flush requests for the graph this window is bound to; a
 *  stale binding's request gets no answer (the owner then refuses the write). */
export function subscribeOwnerFlush(): () => void {
  let alive = true;
  let unsub = () => {};
  let unsubRename = () => {};
  const subscribeRename = backend().onOwnerPageRenamed;
  if (subscribeRename) void readOwnedResource(ownedWhen(() => alive), subscribeRename.call(backend(), (rename) => {
    if (rename.binding_generation !== captureBinding().backendGeneration) return;
    void applyOwnerPageRename(rename).catch((error) => pushToast(msg("graph-rewrite-rename-failed", { error: String(error) }), "error"));
  }), (stop) => stop()).then((result) => { if (result.kind === "current") unsubRename = result.value; });
  const subscribe = backend().onOwnerFlushRequest;
  if (!subscribe) return () => { alive = false; unsubRename(); };
  void readOwnedResource(
    ownedWhen(() => alive),
    subscribe.call(backend(), (request) => {
      if (request.binding_generation !== captureBinding().backendGeneration) return;
      void answerOwnerFlush(request.id, request.page, request.binding_generation, request.all);
    }),
    (stop) => stop(),
  ).then((result) => { if (result.kind === "current") unsub = result.value; });
  return () => { alive = false; unsub(); unsubRename(); };
}

async function answerOwnerFlush(id: number, page: string, generation: number, all = false): Promise<void> {
  let saved: boolean;
  try {
    saved = all ? await flushAll() : await flushPage(page);
  } catch {
    saved = false; // a failed barrier is unsaved text, never success
  }
  // Text a component holds outside the document (a title or sheet-cell edit)
  // is not saved by the barrier (review 5 R2).
  if (all ? doc.pages.some((p) => draftPinned(p.name)) : draftPinned(page)) saved = false;
  // A rebinding during the barrier leaves the request with no answer: the
  // owner it came from refuses its write (review 5 R3).
  if (generation !== captureBinding().backendGeneration) return;
  const answer = backend().ownerFlushAnswer?.(id, saved, generation);
  if (answer) void readOwned(bindingOwner(), answer).catch(ignoreLostFlushAnswer);
}

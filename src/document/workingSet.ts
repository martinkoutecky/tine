import { type PageDto, type BlockDto, type PageKind, type PageRead } from "../types";
import { fromFile as file, type BrandedPageTarget as PageTarget } from "../names";
import { holdsCommittedFile, journalFeedDestination, loadedDayDestination, selectedJournalDay, type DayDestination } from "./dayDestination";
import { activatePageInstance, pageInstanceGenerations, retirePageInstance } from "./instance";
import { heldTargets } from "./resultWriteTarget";
import { baseRevFor, deferExternalDelivery, deletePageOnDisk, deliverPendingChanges, forgetSaveState, hostBlocksReload, hostHolds, isConflicted, letGo, pageFrozen, rekeyPage, releaseHolds, setBaseText, unsettledPages, untombstone, whenPublished } from "./host/wiring";
import { doc, editPages, hydrateWorkingSet, setDoc, setPageKind, setPageDay, writeWholePages, loadedPage, loadedPageByPath, type ReadonlyFeedPage } from "./model";
import { batch } from "solid-js";
import { pageClock } from "./queryResultsEpoch";
import { purgePageNodes, toFeedPage, reconcileLoadedPage, emptyPage, foldMarkedPageHeader, lonePlaceholder, type WorkingPage } from "./convert";
import { notifyDocumentChange } from "./changeNotice";
import { invalidateUndoForPage, clearUndoHistory, reshapeHistory } from "./history";
import { captureBinding, bindingCurrent, clearOnBindingInvalidated, invalidateBinding } from "../binding";
import { bindingOwner, ownedWhen, readOwned, type Owner } from "../owned";
import { backend } from "../interface";
import { sidebar } from "./sidebar";
import { bumpPageInventoryRev } from "../graphSession";
import { captureHistoryEditorContext, editingId, endEdit, restoreHistoryEditorContext, startEditing } from "./editorController";
import { BUILTIN_HIDE, clearSeededFacets, splitProps } from "../text";
import { clearParseCache } from "../text/parse";
import { isBlockMoving } from "./edits/moves";
import { ensureEmptyBlock } from "./edits/blocks";
import { keepPlace } from "./edits/identity";
import { missing_feed_head } from "../interface/wasm/lsdoc_wasm.js";
import { localDayKey } from "../journal";
import { graphRewriteFrozen } from "./graphRewriteState";
import { pushToastUnique } from "../toasts";
import { render, renderEnglish, t } from "../i18n";
import { dbg } from "../debug";
import { msg, type UiText } from "../i18n";
import { admitRead, canReadAgain, invalidatePageRead, ReadAgain } from "./readAdmission";
import { conflictPolicyAlwaysAsk, holdExternalChange } from "../conflictPolicy";
import type { GraphChange } from "../graphAnswers";
import type { Content } from "./host/client";

let publishIdentityNavigation: ((from: PageTarget, to: PageTarget) => void) | null = null;
/** The UI installs the exact-path route, tab, Recent and sidebar rewrite. */
export function installPageIdentityNavigation(handler: (from: PageTarget, to: PageTarget) => void): void {
  publishIdentityNavigation = handler;
}

/** Adopt an effective-name change for the same physical page. Navigation is
 * rekeyed first, then the working set and its save baseline change together;
 * the page keeps its text, so it keeps the revision that text was read at.
 * External changes require a safe reload disposition; an acknowledged own
 * save may retain newer unsaved editor text under the new name. */
export function rekeyPageIdentityByPath(id: string, newName: string, ownSaved = false): boolean {
  const old = doc.pages.find((page) => page.id === id && page.name !== newName);
  if (!old) return false;
  const oldName = old.name;
  if (doc.pages.some((page) => page.name === newName && page.id !== id)) return false;
  if (isConflicted(old.name) || (!ownSaved && reloadDisposition(old.name) !== "reload")) return false;
  const from: PageTarget = file(id, oldName, old.kind);
  const to: PageTarget = file(id, newName, old.kind);
  if (!publishIdentityNavigation) return false;
  // Views see the new name of the route and of the page in one step.
  const publish = publishIdentityNavigation;
  batch(() => {
    publish(from, to);
    invalidatePageRead(oldName);
    invalidatePageRead(newName);
    rekeyPage(oldName, newName);
    editPages([oldName, newName], (state) => {
      const page = state.pages.find((candidate) => candidate.id === id && candidate.name === oldName);
      if (page) { page.name = newName; page.title = newName; }
      state.feed = state.feed.map((name) => name === oldName ? newName : name);
      for (const node of Object.values(state.byId)) if (node.page === oldName) node.page = newName;
    });
  });
  invalidateUndoForPage(oldName);
  return true;
}

/** One file has one working copy: a read may call a loaded file by another name.
 * While the window's own new title is on its way to the file, the read is too
 * early and is made again after the write; a read made after that has the file's
 * name, and the loaded page takes it. Null: the file is loaded under the read's
 * name now, or not at all. O(1). */
export function oneCopy(dto: { readonly id?: string; readonly name: string }): PageLoadRefusal | null {
  const held = dto.id ? loadedPageByPath(dto.id) : undefined;
  if (!dto.id || !held || held.name === dto.name) return null;
  const { id } = dto, owed = hostBlocksReload(held.name);
  if (canReadAgain(owed)) throw new ReadAgain(() => whenPublished(id));
  if (!owed && !textPinned(held.name)) {
    // Another file in the name's slot gives way as it does to a load (`slotRefusal`).
    if (loadedPage(dto.name) && reloadDisposition(dto.name) === "reload") forgetPage(dto.name);
    if (rekeyPageIdentityByPath(id, dto.name, true)) return null;
  }
  return { page: held.name, holder: id, requested: id, reason: "unsaved-work" };
}

/** Only walk the written page, never all observed grids. Collect before and
 * after a replacement so removed and newly supplied row identities both fire. */
function matrixRowsForPage(name: string): string[] {
  const ids: string[] = [];
  const visit = (roots: readonly string[]) => {
    for (const id of roots) {
      ids.push(id);
      const node = doc.byId[id];
      if (!node) continue;
      visit(node.children);
    }
  };
  visit(loadedPage(name)?.roots ?? []);
  return ids;
}

/** `by`: whose text it is: another program's, or Tine's in a file; the shown page put together by this window; or the
 * host's answer to this window's own save. */
function upsertPage(dto: WorkingPage, by: "outside" | "window" | "save" = "outside") {
  const own = by === "save";
  invalidatePageRead(dto.name);
  // A real page with this name exists again → lift any delete tombstone so edits
  // to the freshly-(re)created page save normally.
  untombstone(dto.name);
  const existing = doc.pages.find((p) => p.name === dto.name);
  // Self-write echo: the watcher re-reported our OWN just-saved content (Tine's
  // save normally suppresses this, but a synced/polled graph or a self-write-marker
  // gap can still surface it). A reload here rebuilds the page AND calls
  // invalidateUndoForPage, which would drop the undo entry we just pushed for the
  // edit that produced this exact content — that's the "delete a line, Ctrl+Z does
  // nothing" bug. If the incoming content is identical to what we already have, just
  // refresh the save baseline and keep the working copy + undo intact. A GENUINE
  // external change (content differs) still reloads + invalidates (data-safety #42).
  // Equal text under other block keys (an outside change put back) is replaced:
  // no later answer could name those blocks of this copy.
  if (existing && pageContentMatches(dto, existing) && dtoHasSameKeys(dto, existing)) {
    adoptFileKind(dto);
    adoptPageDay(dto, existing);
    if (by !== "window") setBaseText(dto);
    return;
  }
  // Replacing an already-loaded copy means the page's content changed under us
  // (a conflict-resolution / watcher reload). Any undo entry predating this reload
  // is stale — replaying it would clobber the just-loaded (external) version, so
  // drop those entries. (A first load has no prior entries → no-op.)
  const replacing = !!existing;
  // Admission has already protected unsaved input and pinned compositions.
  // Keep an unchanged editor mounted; if its own block changes (it is another node), reopen it on
  // that block with the caret beside the same words, or, the block gone, close it. The old
  // editor's removal blur neither writes nor ends it (`replacedUnderEditor`).
  const matrixRows = matrixRowsForPage(dto.name);
  let after: string[] = [];
  const sameFile = existing && existing.id === dto.id && existing.kind === dto.kind;
  const id = editingId(), was = id ? doc.byId[id] : undefined, editor = { id: id!, raw: was?.raw ?? "", first: existing?.roots[0] === id, context: captureHistoryEditorContext() };
  // Record the load baseline (the on-disk rev) so saves conflict against it. A text
  // this window made is itself typed on the last one of the host's.
  if (by !== "window") setBaseText(dto);
  batch(() => {
    if (own) reshapeHistory(dto.name);
    const at = own ? null : activatePageInstance(dto.name);
    const write = () => writeWholePages([dto.name], (s) => {
      // Also the first own save of a new page: it has a file now, and is the same page.
      if (sameFile || own && existing) { reconcileLoadedPage(dto, s, by === "outside" ? at : null); return; }
      purgePageNodes(s, dto.name);
      const fp = toFeedPage(dto, s.byId, at ?? pageClock());
      const i = s.pages.findIndex((p) => p.name === dto.name);
      if (i >= 0) s.pages[i] = fp;
      else s.pages.push(fp);
    });
    if (replacing) write(); else hydrateWorkingSet(write);
    after = matrixRowsForPage(dto.name);
    if (was?.page === dto.name && doc.byId[id!] !== was) { endEdit("external-reload"); reopenEditor(dto, editor); }
  });
  notifyDocumentChange({ kind: "rows", rows: [...matrixRows, ...after] });
  if (replacing && !own) invalidateUndoForPage(dto.name);
}

/** Whether a file holds a journal day is the store's answer (`page_entry_in`:
 * by its path), carried on every read of it. A slot holding that file takes
 * it, so a guess made before the file was read (a route's kind, a creation)
 * never outlives the read (GH #863). Guesses carry no revision. O(1). */
function adoptFileKind(dto: PageDto & { id?: string }): void {
  if (typeof dto.rev === "string" && dto.id) setPageKind(dto.name, dto.id, dto.kind);
}

/** Record the day owner's address on the loaded copy of the same file. */
function adoptPageDay(dto: WorkingPage, existing: ReadonlyFeedPage): void {
  if (dto.day !== undefined && (existing.day !== dto.day || existing.proposalPath !== dto.proposalPath)) {
    setPageDay(dto.name, dto.day, dto.proposalPath);
  }
}

/** Install the page host's text (or, for null, its "no file") as loaded page
 * `name`'s content: the slot keeps its name and title, and takes the text's
 * kind (a host read's is the store's answer for the file); `path` names the
 * file when the page had none and the host supplies file content. A no-file
 * reply's path is only a creation proposal. Only `host/wiring.ts` calls this. */
export function installPageContent(name: string, dto: PageDto | null, path?: string | null, own = false): void {
  upsertPage(hostPageText(name, dto, path), own ? "save" : "outside");
}

/** `installPageContent` of a text this window made from the shown page (a move
 * put back, a landed alias draft), whose blocks keep their keys. */
export function installWindowText(name: string, dto: PageDto): void {
  upsertPage(hostPageText(name, dto), "window");
}

function hostPageText(name: string, dto: PageDto | null, path?: string | null): WorkingPage {
  const page = loadedPage(name);
  // "No file" is held in the format of the file it will be written to, as a
  // created page is (ORG-CREATED-FORMAT): on an Org graph the host resolves a
  // new page to `.org`, so its first edits must be spelled as Org.
  const file = page?.id ?? path ?? null;
  const text = dto ?? { format: page?.format, ...emptyPage(name, page?.kind ?? "page", file) };
  return { ...text, name, kind: dto?.kind ?? page?.kind ?? text.kind, title: page?.title ?? text.title,
    id: page?.id ?? (dto ? path ?? undefined : undefined), rev: dto ? dto.rev : null,
    day: page?.day, proposalPath: page?.proposalPath };
}

/** Where a caret at `at` in `was` is in `now`, the text another program changed: beside the same words. */
export function carriedOffset(was: string, now: string, at: number): number {
  const shorter = Math.min(was.length, now.length);
  let head = 0, tail = 0;
  while (head < shorter && was[head] === now[head]) head++;
  if (at <= head) return at;
  while (tail < shorter - head && was[was.length - 1 - tail] === now[now.length - 1 - tail]) tail++;
  if (at > was.length - tail) return now.length - (was.length - at);
  // Changed on both sides of it: after as much of the text before it as is still there.
  const start = Math.max(head, at - 200);
  for (let from = start; from === start || from <= at - 3; from++) {
    const found = now.indexOf(was.slice(from, at), head);
    if (found >= 0) return found + at - from;
  }
  return at === was.length - tail ? now.length - tail : head;
}

/** Reopen the editor on its own block in replaced page `dto`; the first block of
 *  a page with no file any more goes to its seeded bullet. Gone: say so. */
function reopenEditor(dto: PageDto, { id, raw, first, context }: { id: string; raw: string; first: boolean; context: ReturnType<typeof captureHistoryEditorContext> }): void {
  const seeded = first && !loadedPage(dto.name)!.roots.length && dto.rev == null, block = seeded ? ensureEmptyBlock(dto.name) : id;
  if (!block || doc.byId[block]?.page !== dto.name) pushToastUnique(msg("document-block-changed"), "error");
  // Null without a mounted editor surface (no caret to keep): open at the start.
  else if (context) {
    const [was, now] = [raw, doc.byId[block].raw].map((text) => splitProps(text, BUILTIN_HIDE, dto.format).visible);
    const at = (offset: number) => carriedOffset(was, now, offset), { selectionStart, selectionEnd, codeBodyStart } = context;
    restoreHistoryEditorContext({ ...context, blockId: block, selectionStart: at(selectionStart), selectionEnd: at(selectionEnd),
      ...(codeBodyStart !== undefined && { codeBodyStart: at(codeBodyStart) }) }, now.length);
  }
  else startEditing(block, 0);
}

/** Whether a reload DTO carries the SAME content (page-property pre-block + every
 *  block's raw + tree shape, ignoring block ids) as the page already in memory —
 *  i.e. a self-write echo, not a real external change. Lets `upsertPage` skip a
 *  needless reload that would otherwise reset block identities and invalidate the
 *  undo history for content we already hold. */
function pageContentMatches(dto: PageDto & { id?: string }, page: ReadonlyFeedPage): boolean {
  if ((dto.id ?? "") !== (page.id ?? "")) return false;
  if ((dto.format ?? "md") !== page.format) return false;
  // An open page-header editor is the pre-block shown as a root (J5): compare
  // the file's form, or the host's answer to the editor's own Open reads as
  // a change and the reload moves the editor off the header.
  const folded = foldMarkedPageHeader(page);
  if (!folded || (dto.pre_block ?? null) !== (folded.preBlock ?? null)) return false;
  const roots = folded.rootIds;
  // A file with no body (0 bytes, or page properties only) is shown as one empty
  // bullet (`ensureEmptyBlock`), and saving that bullet writes no body: the same
  // content. Otherwise the host's answer to the Open that a click on the bullet
  // sends (or the echo of emptying a page) replaced the page under the new
  // editor, which found no block and closed (GH #689).
  if (dto.blocks.length === 0 && lonePlaceholder(roots)) return true;
  const eq = (b: BlockDto, id: string): boolean => {
    const n = doc.byId[id];
    if (!n || n.raw !== b.raw || n.children.length !== b.children.length) return false;
    return b.children.every((cb, i) => eq(cb, n.children[i]));
  };
  return dto.blocks.length === roots.length && dto.blocks.every((b, i) => eq(b, roots[i]));
}

/** For a DTO of the same content: whether its blocks have the loaded keys too. A page whose header draft cannot be
 * saved yet stays as it is. */
function dtoHasSameKeys(dto: PageDto, page: ReadonlyFeedPage): boolean {
  const eq = (blocks: BlockDto[], ids: readonly string[]): boolean =>
    blocks.every((block, i) => block.id === ids[i] && eq(block.children, doc.byId[ids[i]].children));
  const folded = foldMarkedPageHeader(page);
  return !folded || eq(dto.blocks, folded.rootIds);
}

/** Why a requested page file did not take its name slot (GH #254 family;
 * master 7bd793bd0). The working set is keyed by name, so a second file with
 * the same name (a duplicate journal day left by sync delivery or a date-format
 * change, or a same-named page opened by path) can hold the slot. `holder` and
 * `requested` are graph-relative paths; null means a page with no file yet.
 * `reason` `"unsaved-work"`: the holder has uncommitted input (an edit, a save
 * in flight, a conflict, an active editor, a component draft), so replacing it
 * would discard that input. A holder without such input is simply replaced. */
export interface PageLoadRefusal {
  readonly page: string;
  readonly holder: string | null;
  readonly requested: string | null;
  readonly reason: "unsaved-work";
}

/** The one answer to "may `dto` take its name slot": null when the slot is
 * empty, already holds the same file, or holds another file that is safe to
 * replace. O(loaded pages). */
function slotRefusal(dto: WorkingPage): PageLoadRefusal | null {
  const existing = loadedPage(dto.name);
  const requested = dto.id ?? dto.proposalPath ?? null;
  const holder = existing?.id ?? existing?.proposalPath ?? null;
  if (!existing || (holder === requested && existing.id === dto.id) || reloadDisposition(dto.name) === "reload") return null;
  letGo(dto.name);
  return { page: dto.name, holder, requested, reason: "unsaved-work" };
}

/** Explain the refusal in the current UI language. O(message length). */
export function pageLoadRefusalMessage(refusal: PageLoadRefusal): string {
  return render(msg("document-load-refused", pageLoadRefusalArgs(refusal)));
}

function pageLoadRefusalArgs(refusal: PageLoadRefusal, after = "") {
  return { page: refusal.page, holder: refusal.holder ?? "", hasHolder: refusal.holder === null ? 0 : 1,
    requested: refusal.requested ?? "", hasRequested: refusal.requested === null ? 0 : 1, after, hasAfter: after ? 1 : 0 };
}

/** Show `pageLoadRefusalMessage` as a sticky error (the user must act), once
 * while an identical one is visible. `after` is appended (what the refusal
 * stopped). Returns the message. O(visible toasts). */
export function reportPageLoadRefusal(refusal: PageLoadRefusal, after?: string): string {
  const message = msg("document-load-refused", pageLoadRefusalArgs(refusal, after));
  pushToastUnique(msg("document-load-refused", pageLoadRefusalArgs(refusal, after)), "error");
  return renderEnglish(message);
}

/** Load a page into the working set, or replace a clean loaded copy whose revision changed (used by
 *  satellite surfaces — sidebar / query results / embeds — so they render the
 *  same live, editable nodes as the main view). Idempotent: never clobbers an
 *  already-loaded page's in-progress edits. Returns null when the slot now holds
 *  the requested file (or its live copy), else the refusal. Every caller must
 *  act on it and never read `loadedPage` as though the file loaded (guard:
 *  `src/refusedReplacement.guard.test.ts`). `write`: a write builds on this
 *  read, so "always ask" never keeps the older copy in its place. Cost
 *  O(loaded pages + page blocks). */
export function ensurePageLoaded(dto: WorkingPage, write = false): PageLoadRefusal | null {
  const elsewhere = oneCopy(dto);
  if (elsewhere) return elsewhere;
  const existing = doc.pages.find((p) => p.name === dto.name);
  if (existing && existing.id === dto.id && (dto.id || existing.proposalPath === dto.proposalPath)) {
    adoptPageDay(dto, existing);
    // Same file does not mean same content: a merge can publish while this
    // window holds only a loaded copy. Reuse the feed's guarded replacement
    // and deferred replay; unchanged revisions need no body comparison.
    // Equal bytes can name other blocks: an outside change that was put back gave a line a new key.
    if (dto.rev !== undefined && (dto.rev !== baseRevFor(dto.name) || !dtoHasSameKeys(dto, existing))) return upsertUnlessDirty(dto, !write);
    adoptFileKind(dto);
    return null;
  }
  // A path-pinned route may intentionally load a duplicate-day stray with the
  // same logical title as the canonical journal. Replace a safe name slot with
  // the exact requested file, but never discard unsaved edits or an active editor
  // while its backend read was in flight.
  const refusal = slotRefusal(dto);
  if (refusal) return refusal;
  upsertPage(dto);
  evictIfNeeded();
  return null;
}

/** Prepare the selected day for admission into the file's title slot. */
export function journalWorkingPage(page: PageRead, target: DayDestination): WorkingPage {
  return {
    ...page, id: target.proposed ? undefined : target.path,
    proposalPath: target.proposed ? target.path : undefined,
  };
}

/** Hold the uniquely loaded file for each journal day in one pass over the
 * working set. Ask the day owner for cold days and days with several files. */
export function loadedJournalDestinations(): ReadonlyMap<number, DayDestination | undefined> {
  const days = new Map<number, DayDestination | undefined>();
  for (const page of doc.pages) {
    const target = loadedDayDestination(page);
    if (target && !target.proposed) days.set(target.day, days.has(target.day) ? undefined : target);
  }
  return days;
}

/** Admit the exact read or proposal selected for a day, through the same
 * working set and host as other edits. An unreadable day rejects the read. */
export function admitJournalDay(day: number, owner: Owner, after: string): Promise<AdmittedJournalDay | null> {
  return withJournalDay(day, owner, selected => admitSelectedJournalDay(selected, after));
}

async function withJournalDay<T>(day: number, owner: Owner, apply: (day: NonNullable<ReturnType<typeof selectedJournalDay>>) => T): Promise<T | null> {
  const result = await admitRead(ownedWhen(owner), async () => selectedJournalDay(await backend().journalDay(day)),
    selected => selected ? [selected.target.name] : [],
    selected => selected ? apply(selected) : null);
  return result.kind === "current" ? result.value : null;
}

/** Install the day owner's held read for a write, or its proposal. */
export function admitSelectedJournalDay({ page, target }: NonNullable<ReturnType<typeof selectedJournalDay>>, after: string): AdmittedJournalDay | null {
  const input = journalWorkingPage(page, target);
  const refusal = ensurePageLoaded(input, true);
  if (refusal) {
    reportPageLoadRefusal(refusal, after);
    return null;
  }
  return { name: input.name, file: target.path, target };
}

/** Load the file `name` resolves to as the page holding `name`, for a write
 * that must land in that file. One page read. The slot takes
 * that file (or `absent` when the page has no file yet) through
 * `ensurePageLoaded`, so another file holding the name is replaced when it has
 * no uncommitted input and refused (`"unsaved-work"`) when it has: the write
 * never lands in a file other than the one the name resolves to. Admitted, it
 * answers the target: the slot the file now holds, which is the resolved
 * page's own name (another spelling, an alias or a date can resolve to it),
 * and that file (null: none yet, the slot under `absent`'s name). "stale"
 * when `owner` retired; a failed read rejects. With `reuseAt`, a loaded page
 * that already holds that file (null: none yet) is admitted without a read. */
export async function admitPageFile(
  name: string, kind: PageKind, owner: Owner, absent: PageDto, reuseAt?: string | null,
): Promise<PageAdmission> {
  if (reuseAt !== undefined && owner() && holdsCommittedFile(loadedPage(name), reuseAt)) return { kind: "admitted", target: { name, file: reuseAt } };
  const result = await admitRead(owner, () => backend().getPage(name, kind), dto => [name, ...(dto ? [dto.name] : [])], (dto): PageAdmission => {
    const page: PageDto & { id?: string } = dto ?? absent;
    const refusal = ensurePageLoaded(page, true);
    return refusal ? { kind: "refused", refusal } : { kind: "admitted", target: { name: page.name, file: page.id || null } };
  });
  return result.kind === "stale" ? result : result.value;
}

/** Where an admitted write lands: the name slot and the file it holds (null: no file yet). */
export interface AdmittedPage { readonly name: string; readonly file: string | null }
export interface AdmittedJournalDay extends AdmittedPage {
  readonly file: string;
  readonly target: DayDestination;
}

export type PageAdmission = { readonly kind: "stale" } | { readonly kind: "refused"; readonly refusal: PageLoadRefusal }
  | { readonly kind: "admitted"; readonly target: AdmittedPage };

/** Admit a routed DTO when safe, retaining the live copy if replacement is unsafe.
 * Marks the document loaded so later dirty pages can save; it neither dirties this
 * page nor starts a save. Returns the refusal when another file holding the name
 * has unsaved work; the route must not present that file as the requested one.
 * Cost O(loaded pages + page blocks + cached sheet dimensions), plus evicted
 * page blocks if the working set exceeds its cap. */
export function loadRoutedPage(dto: WorkingPage): PageLoadRefusal | null {
  const refusal = ensurePageLoaded(dto);
  if (refusal) return refusal;
  setDoc("loaded", true);
  return null;
}

/** Load/reload bundled Guide pages into the working set without making them the
 *  main feed. Re-open uses this to re-derive the read-only virtual pages from
 *  the backend templates instead of trusting stale in-memory copies. */
export function loadGuidePages(dtos: PageDto[]) {
  for (const dto of dtos) {
    upsertPage({ ...dto, read_only: true, guide: true });
  }
  evictIfNeeded();
}

/** Drop a page from the working set + feed and clear its dirty/baseline/conflict
 *  state — WITHOUT touching disk. Use when the page no longer exists on disk and
 *  the user accepts that (e.g. resolving an external-deletion conflict with "use
 *  disk version"): otherwise the unsaved in-memory copy is left untracked — not
 *  dirty, not conflicted — and is silently lost at close. */
export function forgetPage(name: string) {
  const matrixRows = matrixRowsForPage(name);
  feedTargets.delete(name);
  forgetSaveState(name);
  // The page is leaving the working set; a stale undo snapshot must not be able to
  // re-add it (and, with baseRev gone, recreate an externally-deleted file).
  invalidateUndoForPage(name);
  writeWholePages([name], (s) => {
    purgePageNodes(s, name);
    const pi = s.pages.findIndex((p) => p.name === name);
    if (pi >= 0) s.pages.splice(pi, 1);
    const fi = s.feed.indexOf(name);
    if (fi >= 0) s.feed.splice(fi, 1);
  });
  retirePageInstance(name);
  notifyDocumentChange({ kind: "rows", rows: matrixRows });
}

/** Delete through the page host: ordinary input is published first; a conflict
 *  retains input until deletion applies (STEP3 §12, L2-04). The loaded page leaves
 *  the working set only once the file is gone. A refused or failed delete keeps
 *  the page and its input. Returns whether the file was deleted; the optional
 *  `reportFailure` receives the reason already known at the refusal boundary.
 *
 *  `retireRoutes` receives the checked file path, if known, once the disk delete has
 *  succeeded and before the page leaves the working set, so no pane can render
 *  a route that names an already-purged page (GH #376: a black frame on
 *  Android). It must do UI-only work such as closing pane routes; if it throws,
 *  the delete still completes and the page is still retired. It never runs when
 *  the delete is refused or fails.
 *
 *  `confirmedPath` holds the target across confirmation. Null means the view
 *  held no file. `path` is the menu or caller's route target.
 *
 *  `file`: delete exactly the loaded file at `path`, one of several files
 *  claiming this name (GH #978), at the revision this window holds. The name
 *  lives on in the other files, so its favorite stays. */
export async function deletePage(
  name: string,
  kind: PageKind,
  path?: string,
  retireRoutes?: (path: string | undefined) => void,
  reportFailure?: (reason: UiText) => void,
  confirmation?: { confirmedPath: string | null; file: boolean },
): Promise<boolean> {
  const refused = (reason: UiText) => { reportFailure?.(reason); return false; };
  if (graphRewriteFrozen()) return refused(msg("page-write-busy", { operation: "delete", scope: "graph", page: "" }));
  const binding = captureBinding();
  const loaded = loadedPage(name);
  const file = confirmation?.file ?? false;
  const heldPath = loaded?.id ?? null;
  const checkedPath = confirmation ? confirmation.confirmedPath : path ?? heldPath;
  if (heldPath !== checkedPath) return refused(msg("delete-reason-target"));
  // L2-04, D-20261022-JJ6: a delete consumes local input only after Applied.
  // Every other outcome leaves the conflicted draft available for recovery.
  let deleted = false;
  const forgetEntries = sidebar?.deleting({ name, pageKind: kind, ...(path ? { path } : {}) }, file);
  try {
    deleted = await deletePageOnDisk(name, kind, checkedPath, reportFailure, file);
  } catch (error) {
    // Keep the raw storage cause in both the debug log and the caller's toast.
    dbg(`page delete failed for ${name}: ${String(error)}`);
    reportFailure?.(msg("delete-reason-storage", { reason: String(error) }));
  }
  if (!deleted || !bindingCurrent(binding)) return false;
  try {
    retireRoutes?.(checkedPath ?? undefined);
  } catch (error) {
    // UI-only: a durable delete still retires the loaded page below.
    dbg(`route retirement after deleting ${name} failed: ${String(error)}`);
  }
  forgetPage(name); // success — now drop it from the working set + feed
  forgetEntries?.();
  // The delete's publication carries a precise change summary (its page, its
  // blocks, the names it linked and the mounted queries it touched; full when
  // aliases regroup), which releases those readers like any publication
  // (D-20261102-PERF row 3). Only the name inventory is bumped here.
  bumpPageInventoryRev();
  return true;
}

// Cap the working set so a long session browsing a big graph doesn't grow byId
// without bound. FIFO-evict pages that aren't pinned: the main feed, anything
// open in the right sidebar, the page being edited, and any page with unsaved
// edits are all kept (evicting a dirty page would lose those edits).
const WORKING_SET_CAP = 80;
type RouteOfTab = { readonly kind: string; readonly name?: string; readonly block?: string; readonly pageKind?: PageKind; readonly path?: string; readonly blockPos?: readonly number[] };
let paneRouteProvider: () => readonly RouteOfTab[] = () => [], tabRouteProvider = paneRouteProvider;
/** The route each pane shows, and every route the tabs hold. */
export function registerPaneRouteProvider(provider: () => readonly RouteOfTab[], tabs: () => readonly RouteOfTab[] = provider) {
  paneRouteProvider = provider;
  tabRouteProvider = tabs;
}
/** Page `name` leaves the working set: the session still saves the places its tabs are zoomed on. */
function keepZoomedPlaces(name: string): void {
  for (const { kind, name: page, pageKind, path, block, blockPos } of tabRouteProvider())
    if (kind === "page" && page === name && block && pageKind && !blockPos) keepPlace({ uuid: block, page, pageKind, path });
}
let selectedRootsProvider: () => readonly string[] = () => [];
/** The block selection's held roots. Eviction keeps their pages loaded. */
export function registerSelectedRootsProvider(provider: () => readonly string[]) {
  selectedRootsProvider = provider;
}
/** Text the user typed that its page does not have, and that no save can send.
 * `parts` says which pieces of typing this is: an object each, the same one for
 * as long as that piece is the same, a new one for the next (a cell opened again
 * is a new piece). The "not saved" sign ages each piece by it. */
export interface UntakenText { page: string; text: string; parts: readonly object[] }
const draftPins = new Map<() => string | null | undefined, (() => UntakenText | null) | undefined>();
// The old graph's refused text is not the new graph's; its surfaces keep their pins.
clearOnBindingInvalidated(() => { for (const page of draftPins.keys()) draftPins.set(page, undefined); });
/** Keep the page a draft outside the block editor will write to (e.g. a sheet
 * prop cell, the page-title rename input) from being evicted OR replaced by a
 * navigation/feed/watcher reload (og 15a K17a; og 20b contract 2 — one registry
 * answers both, via `pinnedPages` and `reloadDisposition`). `page` is called at
 * each check and names a store page name (null/undefined pins nothing). `untaken`
 * is the draft's text its page refused or was not given yet: the unsaved-work
 * answer (`flushAll`, `readUnsavedReport`) counts it, so nothing that ends an
 * editor's life can pass over it. Returns the unpin function; nothing unpins automatically — call it
 * from `onCleanup`. The pin is not cleared by a graph switch (it is re-read
 * against the new graph). O(1) to register; each eviction check calls every
 * registered accessor. */
export function pinPageWhileDrafting(page: () => string | null | undefined, untaken?: () => UntakenText | null): () => void {
  draftPins.set(page, untaken);
  return () => {
    draftPins.delete(page);
    releaseHolds(); // host content mailed while the draft held the page
    deliverPendingChanges(); // a watcher change declined for this draft (GH #337)
  };
}
/** Every draft's text that its page does not have. O(drafts). */
export const untakenTexts = (): UntakenText[] => [...draftPins.values()].flatMap((untaken) => untaken?.() ?? []);
/** The one question before a surface gives up its {@link UntakenText}: discard it (true), or go back. False after a graph switch. */
export async function confirmDiscardUntaken({ page, text }: UntakenText): Promise<boolean> {
  const answer = await readOwned(bindingOwner(), backend().confirm(`${page}\n${text}`, { title: t("unsaved-recovery-unsaved-changes"), okLabel: t("confirm-discard-changes"), cancelLabel: t("confirm-go-back") }));
  return answer.kind === "current" && answer.value;
}
const viewportPins = new Set<() => string | null | undefined>();
/** Keep a page that a live surface is showing near the viewport, or retaining
 * for an open in-page search (or a rename helper's edited pages through its
 * request and put-back, `renameHelpers.ts`), from being evicted (GH #849). Without this, more source pages near the view than the
 * working set holds evict each other and reload for ever on an idle page. It only
 * answers eviction: a clean page still takes reloads. The set can exceed the cap
 * by what the surface holds, as other pins do. O(1) to register; each eviction
 * check calls every registered accessor. Call the returned unpin from `onCleanup`. */
export function pinPageNearViewport(page: () => string | null | undefined): () => void {
  viewportPins.add(page);
  return () => { viewportPins.delete(page); };
}
/** The page's shown text is pinned against replacement: a block move is in flight (any page) or a component
 * draft pinned it. The page host's client asks it (`DocumentPort.holds`); `reloadDisposition` skips on it. */
export function textPinned(name: string): boolean { return isBlockMoving() || draftPinned(name); }
export function draftPinned(name: string): boolean {
  for (const draft of draftPins.keys()) if (draft() === name) return true;
  return false;
}
function pinnedPages(includeFeed = true): Set<string> {
  const pin = new Set<string>(includeFeed ? doc.feed : []);
  for (const draft of draftPins.keys()) { const name = draft(); if (name) pin.add(name); }
  for (const shown of viewportPins) { const name = shown(); if (name) pin.add(name); }
  for (const r of paneRouteProvider()) {
    if (r.kind === "page" && r.name) pin.add(r.name);
  }
  sidebar?.pin(pin);
  // Input the host has not answered, a conflict, or a transfer in progress:
  // evicting the page would drop that input.
  for (const name of unsettledPages()) pin.add(name);
  const ed = editingId();
  if (ed && doc.byId[ed]) pin.add(doc.byId[ed].page);
  // The selection, the open date picker and the recordings write to their blocks later.
  for (const id of [...selectedRootsProvider(), ...heldTargets()]) if (doc.byId[id]) pin.add(doc.byId[id].page);
  return pin;
}

/** L10-03: the feed surfaces nominate only measured days away from EVERY
 * viewport. Keep feed order but release document text and undo. No disk IO.
 * Safety/near-viewport pins may exceed the 12-day retention bound. */
export function retireFeedPages(offscreen: readonly string[]): string[] {
  if (graphRewriteFrozen() || isBlockMoving()) return [];
  const feed = new Set(doc.feed);
  let count = doc.pages.filter(page => feed.has(page.name)).length;
  if (count <= 12) return [];
  const pins = pinnedPages(false);
  const retired: string[] = [];
  const matrixRows: string[] = [];
  hydrateWorkingSet(() => writeWholePages(retired, state => {
    for (const name of offscreen) {
      if (count <= 12) break;
      if (!feed.has(name) || pins.has(name) || pageFrozen(name) || reloadDisposition(name) !== "reload") continue;
      const i = state.pages.findIndex(page => page.name === name);
      if (i < 0) continue;
      for (const id of matrixRowsForPage(name)) matrixRows.push(id);
      keepZoomedPlaces(name);
      purgePageNodes(state, name);
      state.pages.splice(i, 1);
      retired.push(name);
      count--;
    }
  }));
  for (const name of retired) {
    forgetSaveState(name);
    invalidateUndoForPage(name);
    retirePageInstance(name);
  }
  notifyDocumentChange({ kind: "rows", rows: matrixRows });
  return retired;
}

/** Replace a page in the working set from a fresh DTO (e.g. resolving a conflict
 *  with the disk version, or a watcher reload). Updates the main view and any
 *  satellite that shows it, since they share `byId`. */
export function reloadPage(dto: PageDto & { id?: string }) {
  upsertPage(dto);
}

/** A watcher result may arrive after the user starts editing. Keep the explicit
 * conflict-bar reload above as the only unconditional replacement. */
export function reloadPageIfStillSafe(name: string, dto: PageDto & { id?: string }): boolean {
  if (reloadDisposition(name, dto.id ?? null) !== "reload") return false;
  upsertPage(dto);
  return true;
}

export function evictIfNeeded() {
  if (doc.pages.length <= WORKING_SET_CAP) return;
  const pin = pinnedPages();
  const evicted: string[] = [];
  const matrixRows: string[] = [];
  hydrateWorkingSet(() => writeWholePages(evicted, (s) => {
    // Oldest first (insertion order); stop once at the cap or only pinned left.
    for (let i = 0; i < s.pages.length && s.pages.length > WORKING_SET_CAP; ) {
      const name = s.pages[i].name;
      if (pin.has(name)) {
        i++;
        continue;
      }
      for (const id of matrixRowsForPage(name)) matrixRows.push(id);
      keepZoomedPlaces(name);
      purgePageNodes(s, name);
      s.pages.splice(i, 1);
      evicted.push(name);
    }
  }));
  for (const name of evicted) retirePageInstance(name);
  notifyDocumentChange({ kind: "rows", rows: matrixRows });
}

/** Clear the entire working set. Used for test isolation and when switching
 *  graphs; normal navigation is additive (keeps satellite pages alive). Also
 *  cancels queued saves and clears dirty flags after the caller flushes the old
 *  graph. An IPC save already issued cannot be cancelled here. */
export function resetStore() {
  // Also forgets the binding's page client (its input was settled or reported
  // by the caller) and the baseline/tombstone state (host/wiring.ts).
  invalidateBinding();
  // Drop undo/redo history: it holds page snapshots from the OLD graph; an undo
  // after a graph switch would otherwise restore (and save) those into the new
  // graph, even creating a foreign page there.
  clearUndoHistory();
  // Release graph text and owner observers eagerly, before publishing new nodes.
  clearSeededFacets();
  clearParseCache();
  notifyDocumentChange({ kind: "reset" });
  for (const name of pageInstanceGenerations.keys()) retirePageInstance(name);
  setDoc({ byId: {}, pages: [], feed: [], loaded: false });
  endEdit("graph-switch");
}

// A navigation/feed load must NOT replace a page that holds unsaved input with a
// fresh disk DTO — e.g. you edited it in the sidebar, then opened it in the main
// view before the debounce saved, or it is open in a block editor / title rename /
// sheet cell. Keep the live nodes; the disk version would otherwise be served and
// the next save could write it, silently dropping the edit (GH #304 family, og 20b
// contract 2). Same gate as the watcher: `reloadDisposition`. (reloadPage / "use
// disk version" still replace explicitly via upsertPage — that is the user's choice.)
//
// Returns the refusal when ANOTHER file holding the name has unsaved input; the
// caller must not publish the name as though the requested file were loaded.
function upsertUnlessDirty(dto: WorkingPage, asks = true): PageLoadRefusal | null {
  const refusal = oneCopy(dto) ?? slotRefusal(dto);
  if (refusal) return refusal;
  const loaded = loadedPage(dto.name);
  const disp = loaded ? reloadDisposition(dto.name, dto.id ?? null) : "reload";
  // A held page ("skip") keeps its loaded copy, and the declined read replays
  // through the watcher's deferred reload once the hold releases, so a feed or
  // navigation read landing mid-hold is never silently dropped (master
  // ba80a151e). A "conflict" page's own save settles it.
  if (disp === "skip" && (dto.rev == null || dto.rev !== baseRevFor(dto.name))) deferExternalDelivery(dto.name, { name: dto.name, kind: dto.kind, path: dto.id, created: false, removed: false });
  // "Always ask" keeps a loaded copy of the same file; the bar offers the read.
  if (disp === "reload" && !(asks && (loaded?.id ?? "") === (dto.id ?? "") && alwaysAskHolds(dto.name, { kind: "page", dto }))) upsertPage(dto);
  return null;
}

/** "Always ask" (conflictPolicy.ts), decided only here: whether loaded page
 * `name` keeps its shown text instead of `incoming`, the text a path would
 * install as this page's file (null: a watcher event, not read yet). Text
 * equal to the shown text holds nothing; that `incoming` is the same file is
 * the caller's to know. A hold records `change` for the bar (default: a
 * change to the page's file). O(page blocks). */
export function alwaysAskHolds(name: string, incoming: Content | null, change?: GraphChange): boolean {
  const page = loadedPage(name);
  if (!page || !conflictPolicyAlwaysAsk()) return false;
  if (incoming && pageContentMatches(hostPageText(name, incoming.kind === "page" ? incoming.dto : null), page)) return false;
  holdExternalChange(name, change ?? { name, kind: page.kind, path: page.id, created: false, removed: false }, !change);
  return true;
}

export type ReloadDisposition = "reload" | "conflict" | "skip";
/** What to do when page `name` changed on disk (external editor / Syncthing),
 *  for the file-watcher reload sites. One rule so the (formerly 4 hand-coded)
 *  branches in Page.tsx can't diverge:
 *  - `"conflict"` — it has unsaved edits / an open conflict: surface a conflict,
 *    NEVER clobber the in-memory edit with the disk version.
 *  - `"skip"` — a block move is mid-flight (the textarea is transiently
 *    blurred), a component draft pinned it (`pinPageWhileDrafting`, which an
 *    IME composition also takes), or a block on it is open in the editor and the
 *    incoming read is not known to be the same file (`incomingFile`, its path):
 *    leave it alone. A same-file read reloads and keeps the editor on its block.
 *  - `"reload"` — safe to replace the loaded copy with the disk version.
 *  Every replacement of a loaded instance except the user's explicit "use disk"
 *  asks this: the watcher, navigation/feed loads (`upsertUnlessDirty`),
 *  and `ensurePageLoaded`. */
export function reloadDisposition(name: string, incomingFile?: string | null): ReloadDisposition {
  // Input the window keeps (`hostBlocksReload`): a reload would clobber it
  // (audit H1). A page the host holds
  // open for this window takes its disk changes as host mail, never a reload.
  if (hostBlocksReload(name)) return "conflict";
  if (textPinned(name) || hostHolds(name)) return "skip";
  // An open editor holds the page against a different file taking its name or
  // the page leaving the working set. A new read of the SAME file (`incomingFile`
  // is its path) is no reason to wait: `upsertPage` carries the editor across.
  const ed = editingId();
  if (ed && doc.byId[ed]?.page === name && (incomingFile === undefined || (loadedPage(name)?.id ?? null) !== incomingFile)) return "skip";
  return "reload";
}

/** Load a single page and make it the main view; publication follows
 * installation, so a refusal changes nothing and is returned. */
export function loadSingle(dto: PageDto & { id?: string }, opts: { endEdit?: boolean } = {}): PageLoadRefusal | null {
  const refusal = upsertUnlessDirty(dto);
  if (refusal) return refusal;
  setDoc("feed", [dto.name]);
  setDoc("loaded", true);
  if (opts.endEdit !== false) endEdit("page-navigation");
  evictIfNeeded();
  return null;
}

// GH #863: a virtual day's id is a save proposal. Keeping it pins header
// gestures to a nonexistent file when an external editor creates another
// accepted filename.
function feedPageOwner(dto: WorkingPage): WorkingPage {
  if (dto.id) {
    const read = { ...dto, id: dto.id };
    const target = journalFeedDestination(read);
    if (target) return journalWorkingPage(read, target);
  }
  if (dto.kind !== "journal" || dto.rev !== null) return dto;
  const { id: _proposal, ...virtual } = dto;
  return virtual;
}

const feedTargets = new Map<string, DayDestination>();
clearOnBindingInvalidated(() => feedTargets.clear());

/** Feed handles retained after the viewport releases a day's document body. */
export function journalFeedTarget(slot: string): DayDestination | undefined {
  const page = loadedPage(slot);
  const live = page && loadedDayDestination(page);
  const target = feedTargets.get(slot);
  return !target || (target.path === live?.path && target.day === live.day) ? live : target;
}

function rememberFeedTarget(page: WorkingPage): void {
  const target = loadedDayDestination(page);
  if (target) feedTargets.set(page.name, target);
}

/** Load the journals feed as the main view. Normal refresh replaces safe pages;
 * a calendar rollover can add the returned days while retaining every existing
 * feed page and its mounted editor. `mergeByDay` orders that retained union
 * by journal date when referenced-only days arrive. An optional owner check refuses stale
 * publication. Publication FOLLOWS installation (master 7bd793bd0): when another
 * file holding a day's name has unsaved input, the old feed stays and the
 * refusal is returned, so the feed never shows that file as the requested day
 * and an edit there never saves to the wrong file; retry once it is released.
 * Returns "published", "stale" for a request no longer live, or the refusal;
 * none is falsy, so a caller must compare, never test truthiness. Cost is O(returned
 * page blocks + loaded pages + feed days + any pages evicted at the working-set
 * cap); no disk write or failure is exposed here. */
export function loadFeed(dtos: WorkingPage[], opts: { endEdit?: boolean; preserveExisting?: boolean; mergeByDay?: boolean; isRequestLive?: () => boolean } = {}): "published" | "stale" | PageLoadRefusal {
  if (opts.isRequestLive?.() === false) return "stale";
  const prepared: WorkingPage[] = [];
  const seen = new Set<string>();
  for (const input of dtos) {
    const d = feedPageOwner(input);
    if (seen.has(d.name)) continue;
    seen.add(d.name);
    prepared.push(d);
    // A calendar rollover adds the new day while keeping every mounted older
    // feed page, including its editor and any unsaved text, as the same object.
    if (opts.preserveExisting && doc.feed.includes(d.name)) {
      const current = journalFeedTarget(d.name);
      if (current?.day === d.day && current?.path === (d.id ?? d.proposalPath)) continue;
    }
    const refusal = opts.preserveExisting ? ensurePageLoaded(d) : upsertUnlessDirty(d);
    if (refusal) return refusal;
  }
  if (opts.isRequestLive?.() === false) return "stale";
  publishFeed(prepared, seen, opts.preserveExisting, opts.mergeByDay);
  setDoc("loaded", true);
  if (opts.endEdit !== false) endEdit("page-navigation");
  evictIfNeeded();
  return "published";
}

function publishFeed(pages: WorkingPage[], seen: Set<string>, preserve = false, byDay = false): void {
  if (!preserve) feedTargets.clear();
  for (const page of pages) rememberFeedTarget(page);
  const names = pages.map(page => page.name);
  if (preserve) for (const name of doc.feed) if (!seen.has(name)) names.push(name);
  if (byDay) names.sort((a, b) => (feedTargets.get(b)?.day ?? 0) - (feedTargets.get(a)?.day ?? 0));
  setDoc("feed", names);
}

/** Append more pages to the journals feed (infinite scroll). A day whose name
 * another file with unsaved input holds is left out, and its refusal returned
 * (publication follows installation, as in `loadFeed`). */
export function appendFeed(dtos: WorkingPage[]): PageLoadRefusal[] {
  const refused: PageLoadRefusal[] = [];
  for (const input of dtos) {
    const d = feedPageOwner(input);
    if (doc.feed.includes(d.name)) continue;
    const refusal = upsertUnlessDirty(d);
    if (refusal) refused.push(refusal);
    else {
      rememberFeedTarget(d);
      setDoc("feed", [...doc.feed, d.name]);
    }
  }
  evictIfNeeded();
  return refused;
}

/** Restore today's first feed row after an in-place deletion (#17). The day
 *  owner supplies any surviving file or a guarded proposal for the next edit. */
export function restoreTodayJournalInFeed(owner: Owner): Promise<PageLoadRefusal | null> {
  const first = doc.feed[0];
  const held = first === undefined ? undefined : journalFeedTarget(first)?.day ?? loadedPage(first)?.day;
  const day = missing_feed_head(localDayKey(), held);
  if (day === undefined) return Promise.resolve(null);
  return withJournalDay(day, owner, ({page, target}) => {
    const input = journalWorkingPage(page, target);
    const refusal = ensurePageLoaded(input);
    if (!refusal) publishFeed([input], new Set([input.name]), true);
    return refusal;
  });
}

// The window's adapter over the outline kernel (crates/tine-outline/src/outline.rs;
// outline-kernel DESIGN §6). The kernel owns what an outline edit does to a
// page; this module marshals the affected pages from the store, asks it, and
// applies its answer in one store mutation. commitOutlineChange records undo,
// applies the change (with a pending write or batched reparenting), hands
// off the editor and marks the changed pages dirty.
import { pushUndo, refuseWrite, tellRefusal, withUndoUnit } from "./history";
import { unwrap } from "solid-js/store";
import type { EditKinds } from "../editKind";
import type { EditKind } from "../interface/ipc.gen";
import type { PageDto } from "../types";
import type { OutlineNode } from "../text";
import { outlineApply, outlineReads } from "../text/parse";
import { graphRewriteFrozen } from "./graphRewriteState";
import { capturePages, markDirty, pageFrozen, persistTransfer, type TransferResult } from "./host/wiring";
import { doc, editPages, keySource, keysUsed, loadedPage, pageReadOnly, writeRaw, type DocState } from "./model";
import { msg } from "../i18n";
import { pushToastUnique } from "../toasts";
import { editorHidePolicy, type HidePolicy } from "../text";
import { newMarks, type Marks } from "./convert";
import { bodyStructureChangeAllowed, bodyStructureVerb } from "./bodyStructure";

export function commitBlockEdit(tag: string, pages: string | readonly string[], write: () => void, kinds: EditKind | EditKinds = "save-block"): void {
  const list = typeof pages === "string" ? [pages] : pages;
  pushUndo(tag, list as string[]);
  write();
  for (const page of list) markDirty(page, kinds);
}

export function commitOutlineChange(
  change: OutlineChange, tag: string, pages = outlineChangePages(change), preservedIds?: readonly string[],
  afterApply?: () => void, aroundApply?: (apply: () => void) => void, beforeApply?: () => void,
  afterApplyInUnit?: () => boolean,
): Promise<TransferResult> {
  const apply = () => aroundApply ? aroundApply(() => applyOutlineChange(change)) : applyOutlineChange(change);
  if (beforeApply || afterApplyInUnit) {
    const ok = withUndoUnit(tag, pages, () => {
      beforeApply?.();
      apply();
      return afterApplyInUnit ? afterApplyInUnit() : true;
    });
    if (!ok) return Promise.resolve({ receiver: null });
  } else {
    pushUndo(tag, pages, preservedIds);
    apply();
  }
  afterApply?.();
  return markOutlineDirty(change);
}

/** Why a verb did nothing (`outline::Reason`). */
export type OutlineRefusal =
  | "depth_cap" | "cycle" | "read_only" | "frozen" | "cross_page_merge"
  | "header_root" | "no_outline_step" | "incomplete" | "unparseable" | "referenced_identity";

/** One kernel verb (`outline::Verb`). Offsets are raw UTF-8 bytes. */
export type OutlineVerb =
  | { verb: "insert_page_start"; page: string; key: string; raw: string; header: boolean }
  | { verb: "remove_page_header"; key: string; successor?: string | null }
  | { verb: "insert_outline"; place: OutlinePlace; blocks: readonly OutlineNode[]; live_ids?: string[]; source?: "imported" | "copy" | "move"; host?: OutlineHostRule; host_referenced?: boolean }
  | { verb: "split"; key: string; raw_offset: number; editor_text?: string; force_child: boolean; children_visible: boolean; keep_start_in_scope: boolean; intent?: "tail_to_first_child" }
  | { verb: "merge"; survivor: string; absorbed: string; absorbed_referenced: boolean }
  | { verb: "merge_many"; survivor: string; absorbed: string[]; referenced: string[] }
  | { verb: "indent"; keys: string[] }
  | { verb: "outdent"; keys: string[]; logical: boolean; retain?: readonly string[] }
  | { verb: "delete"; keys: string[] }
  | { verb: "insert_empty_child"; parent: string; at: number }
  | { verb: "replace_child_orders"; orders: [string, readonly string[]][] }
  | { verb: "move_to"; keys: readonly string[]; to: OutlinePlace; inherit_from?: string | null }
  | { verb: "move_to_page_end"; keys: readonly string[]; page: string; lead: string | null; stub: string | null; placeholder: string | null }
  | { verb: "move_up_down"; keys: string[]; up: boolean; within_siblings?: boolean };

/** Where `move_to` puts the moved blocks (`outline::Place`). A slot's `index`
 *  counts the list before the move. */
export type OutlinePlace =
  | { at: "before" | "after" | "last_child"; key: string }
  | { at: "slot"; parent: string | null; page: string; index: number };
export type OutlineHostRule = "keep" | "if_empty" | "if_blank";

interface Upsert { key: string; raw: string; children: string[]; collapsed?: boolean }
interface PagePatch { name: string; roots?: string[]; header?: [string | null, string]; upserts: Upsert[]; deleted: string[]; kinds: EditKind[] }
export type OutlineNotice = { kind: "id_transferred"; from: string; to: string };

/** A computed, not yet applied, outline change. `editorOffset` is the focus
 *  caret in the editor's UTF-16 units (built-in properties hidden), or null to
 *  keep the caller's caret. */
export interface OutlineChange {
  pages: PagePatch[];
  focus: { key: string; editorOffset: number | null } | null;
  notices: OutlineNotice[];
  keysUsed: number;
  /** `[source, destination]` pages blocks moved between: the host transfers. */
  transfers: [string, string][];
  /** Source IDs of an admitted cut, present even for a cut without IDs. */
  movedIds?: string[];
  /** The marks of blocks that come back under the key they had (a cut's paste). */
  marks?: ReadonlyMap<string, Marks>;
}

/** A block a verb reads, and whether it reads its subtree (`outline::Read`). */
interface OutlineRead { key: string; subtree: boolean }
type Arena = Record<string, { raw: string; children: readonly string[] }>;

/** A block's text as the gesture will have written it, not yet in the store. */
interface EditedBlock { id: string; raw: string }

/** How `outlineChange` marshals pages. `whole` sends every block (the oracle
 *  the read-set marshal is tested against); `fallbacks` counts asks the kernel
 *  found incomplete, which were asked again with whole pages. */
export const outlineMarshal = { whole: false, fallbacks: 0 };

/** The kernel's view of one loaded page: an arena keyed by block id. The
 *  parent links are not sent; the kernel derives them. With `reads`, only the
 *  verb's read set (DESIGN §5.3, `outline::Verb::reads`): each read block, its
 *  ancestors, the siblings beside it and each ancestor, and a whole subtree
 *  where asked, so a structural edit costs O(depth + siblings + subtree), not
 *  O(page). Read from the unwrapped store: a structural edit runs in an event
 *  handler, and reading blocks through the store's proxies cost more than the
 *  kernel (outline-kernel gate 2). The arrays are serialized before anything
 *  else runs, so they are not copied. */
function outlinePage(name: string, reads: readonly OutlineRead[] | null, edited?: EditedBlock) {
  const page = unwrap(loadedPage(name));
  if (!page) return null;
  const byId = unwrap(doc.byId);
  const blocks: Arena = {};
  // The block made from the page's header properties, wherever it now sits:
  // nothing may nest under it (M1 review F3). The kernel compares it only with
  // blocks it reads, so a partial page names it only when it holds it.
  let headerRoot: string | null = null;
  const add = (id: string): boolean => {
    if (blocks[id]) return true;
    const node = byId[id];
    if (!node || node.page !== name) return false;
    blocks[id] = { raw: edited?.id === id ? edited.raw : node.raw, children: node.children };
    if (node.originatedFromPageHeader && headerRoot === null) headerRoot = id;
    return true;
  };
  const pending: string[] = [];
  if (reads) {
    for (const { key, subtree } of reads) {
      // The block, its ancestors, and the siblings beside each. A parent link
      // that disagrees with the children lists leaves a block without its
      // parent; the kernel refuses that page as incomplete.
      const walked = new Set<string>();
      for (let at: string | null = key; at !== null && !walked.has(at) && add(at); at = byId[at].parent) {
        walked.add(at);
        const parent = byId[at].parent;
        const list = parent === null ? page.roots : byId[parent]?.children ?? [];
        const i = list.indexOf(at);
        if (i > 0) add(list[i - 1]);
        if (i >= 0 && i + 1 < list.length) add(list[i + 1]);
      }
      if (subtree && blocks[key]) pending.push(...blocks[key].children);
    }
  } else {
    pending.push(...page.roots);
  }
  // A block listed twice is walked once; the kernel sees the second listing
  // and refuses the page as malformed.
  const walked = new Set<string>();
  while (pending.length) {
    const id = pending.pop()!;
    if (walked.has(id) || !add(id)) continue;
    walked.add(id);
    pending.push(...byId[id].children);
  }
  // The first root is always named when it is the header, even when the read
  // set left it out: the kernel holds it first (GH #210 F1), and a move into
  // root slot 0 need not read it.
  if (headerRoot === null && page.roots.length && byId[page.roots[0]]?.originatedFromPageHeader) headerRoot = page.roots[0];
  return {
    name,
    format: page.format,
    pre_block: page.preBlock,
    roots: page.roots,
    blocks,
    header_root: headerRoot,
    read_only: pageReadOnly(page) || page.guide,
    frozen: graphRewriteFrozen() || pageFrozen(name),
  };
}

/** A parser call (outline_reads_json, outline_apply_json) that threw: the kernel answered nothing. */
class OutlineParserFault extends Error {
  constructor(cause: unknown) { super("outline parser call failed", { cause }); }
}

/** Ask the kernel for `verb` over the named pages. Pure: nothing is applied.
 *  The pages go as the verb's read set; a kernel that finds it incomplete
 *  (a store whose parent links disagree with its children lists, or a read
 *  set that missed a block) is asked again with whole pages. `edited` names a
 *  block whose text a same-gesture edit is about to write: the kernel reads
 *  that text instead of the store's, so a refusal has written nothing. */
export function outlineAnswer(verb: OutlineVerb, pageNames: readonly string[], edited?: EditedBlock, hide?: HidePolicy): OutlineChange | { refused: OutlineRefusal } {
  const bodyVerb = bodyStructureVerb(verb);
  if (!bodyVerb) return { refused: "no_outline_step" };
  verb = bodyVerb;
  const names = [...new Set(pageNames)];
  // The two parser calls. A failure there (a wasm trap; the glue already started a fresh
  // instance) computed nothing, so nothing changes: every caller sees an ordinary refusal and
  // consumes its gesture, instead of an exception that lets the key fall through to the text
  // editor (og-wasm-enter-trap). Any other error (marshalling, reading the answer) stays an exception.
  const parser = (call: () => string): string => {
    try { return call(); } catch (error) { throw new OutlineParserFault(error); }
  };
  let shown = new Set<string>();
  const ask = (reads: readonly OutlineRead[] | null) => {
    const pages = names.map((name) => outlinePage(name, reads, edited)).filter((p) => p !== null);
    shown = new Set(pages.flatMap((p) => Object.keys(p.blocks)));
    return JSON.parse(parser(() => outlineApply(JSON.stringify({ pages, verb, keys: keySource(), hide: editorHidePolicy(hide) }))));
  };
  let answer;
  try {
    const reads = outlineMarshal.whole || verb.verb === "insert_outline" && (!verb.source || verb.source === "imported") || verb.verb === "move_to_page_end" ? null : (JSON.parse(parser(() => outlineReads(JSON.stringify(verb)))) as OutlineRead[]);
    answer = ask(reads);
    // A reorder that gives a block another parent reads what stands under it: that, not the whole page.
    if (reads && answer.refused === "incomplete" && verb.verb === "replace_child_orders") answer = ask(reads.map(({ key }) => ({ key, subtree: true })));
    if (reads && answer.refused === "incomplete") {
      outlineMarshal.fallbacks++;
      answer = ask(null);
    }
  } catch (error) {
    if (!(error instanceof OutlineParserFault)) throw error;
    const cause = error.cause as Error | string;
    pushToastUnique(msg("kernel-outline-edit-failed", { detail: String((cause as Error)?.message ?? cause) }), "error");
    return { refused: "unparseable" };
  }
  if (answer.refused) return { refused: answer.refused as OutlineRefusal };
  const change = answer.ok as { pages: PagePatch[]; focus: { key: string; raw_offset: number | null } | null; notices: OutlineNotice[]; keys_used: number; transfers?: [string, string][]; moved_ids?: string[] };
  const result: OutlineChange = {
    pages: change.pages,
    focus: change.focus && { key: change.focus.key, editorOffset: change.focus.raw_offset === null ? null : answer.editor_offset },
    notices: change.notices,
    keysUsed: change.keys_used,
    transfers: change.transfers ?? [],
    movedIds: change.moved_ids,
  };
  // The kernel writes over a loaded block only if it was shown that block.
  const { byId } = unwrap(doc);
  if (result.pages.some((p) => p.upserts.some((u) => byId[u.key] && !shown.has(u.key)))) return { refused: "no_outline_step" };
  return bodyStructureChangeAllowed(verb, result) ? result : { refused: "no_outline_step" };
}

/** {@link outlineAnswer} for a caller that will write it: inside a command a refusal ends the command. */
export function outlineChange(...ask: Parameters<typeof outlineAnswer>): ReturnType<typeof outlineAnswer> {
  const answer = outlineAnswer(...ask);
  if ("refused" in answer) refuseWrite(answer.refused === "unparseable" ? null : answer.refused === "depth_cap" ? msg("history-command-too-deep") : refusalNotice(answer.refused, ask[0].verb));
  return answer;
}

/** Tell the user why a verb did nothing, when the refusal is theirs to learn
 *  about and no caller has a more specific message. Today that is the page
 *  header (GH #210 F1, D-20261019-H210F2): a move, drop, paste or indent that
 *  would leave the page properties anywhere but first on their page is refused
 *  with a plain info toast, never silently. Every entry path that can hit
 *  `header_root` calls this; indent supplies its verb for a specific explanation. The toast is
 *  unique while it shows (key repeat on Alt+Shift+Up shows it once). A refusal
 *  is not a write: the document is untouched. */
export function noteOutlineRefusal(refused: OutlineRefusal, verb?: OutlineVerb["verb"]): void {
  const why = refusalNotice(refused, verb);
  if (why) tellRefusal(why, "info");
}
const refusalNotice = (refused: OutlineRefusal, verb?: OutlineVerb["verb"]) => refused !== "header_root" ? undefined : msg(verb === "indent"
  ? "kernel-block-cant-be-indented-under-page-properties"
  : "kernel-page-properties-stay-at-the-top-of-the-page");

/** The pages a change edits, for undo snapshots and conflict checks. */
export function outlineChangePages(change: OutlineChange): string[] {
  return change.pages.filter((p) => p.kinds.length).map((p) => p.name);
}

// The pre-change texts of a transfer's pages, captured by `applyOutlineChange`
// for `markOutlineDirty`.
const transferBefore = new WeakMap<OutlineChange, Map<string, PageDto>>();

/** Apply a computed change to the store in one mutation. A block's `parent`
 *  follows from the children lists and roots it was patched with, its `page`
 *  from the patch that lists it (a moved block is deleted from its source
 *  page's patch and upserted in its destination's); `collapsed` changes only
 *  where the kernel decided it (the cache rule, DESIGN §3). An optional
 *  `update` applies the caller's text metadata in the same store mutation. */
export function applyOutlineChange(change: OutlineChange, update?: (s: DocState) => void): void {
  if (change.transfers.length) transferBefore.set(change, capturePages(outlineChangePages(change)));
  keysUsed(change.keysUsed);
  const upserted = new Set(change.pages.flatMap((p) => p.upserts.map((u) => u.key)));
  editPages(outlineChangePages(change), (s) => {
    for (const patch of change.pages) {
      for (const key of patch.deleted) if (!upserted.has(key)) delete s.byId[key];
    }
    for (const patch of change.pages) {
      for (const u of patch.upserts) {
        const node = s.byId[u.key];
        if (node) {
          if (node.raw !== u.raw) writeRaw(s, u.key, u.raw);
          node.children = u.children;
          if (node.page !== patch.name) node.page = patch.name;
          if (u.collapsed !== undefined) node.collapsed = u.collapsed;
        } else {
          s.byId[u.key] = { id: u.key, raw: u.raw, collapsed: u.collapsed ?? false, parent: null, page: patch.name, children: u.children, ...change.marks?.get(u.key) ?? newMarks() };
        }
      }
    }
    for (const patch of change.pages) {
      for (const u of patch.upserts) for (const child of u.children) s.byId[child].parent = u.key;
      if (patch.roots) {
        const page = s.pages.find((p) => p.name === patch.name)!;
        page.roots = patch.roots;
        for (const root of patch.roots) s.byId[root].parent = null;
      }
      if (patch.header) {
        const [previous, next] = patch.header;
        if (previous !== null) delete s.byId[previous].originatedFromPageHeader;
        s.byId[next].originatedFromPageHeader = true;
      }
    }
    update?.(s);
  });
}

/** Save an applied change (DESIGN §6 step 6): each changed page is marked
 *  dirty with its kinds, and blocks that moved between pages go through one
 *  `persistTransfer` (I-3, STEP3 §8), which also marks the other pages. */
export function markOutlineDirty(change: OutlineChange): Promise<TransferResult> {
  const changed = change.pages.filter((p) => p.kinds.length);
  if (!change.transfers.length) {
    for (const p of changed) markDirty(p.name, p.kinds as unknown as EditKinds);
    return Promise.resolve({ receiver: null });
  }
  const before = transferBefore.get(change);
  if (!before) throw new Error("Outline transfer saved without its applied change");
  const kinds = [...new Set(changed.flatMap((p) => p.kinds))] as unknown as EditKinds;
  return persistTransfer(before, kinds, change.transfers);
}

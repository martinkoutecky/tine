import { persistedCard } from "../ui";
import { isGuideRouteName } from "../pageTargetResolution";
import { msg, t, renderEnglish } from "../i18n";
import { reportUiFailure } from "../uiFailure";
import { backend } from "../backend";
import { normalizeFriendlyPageMatchScope, normalizeQueryDisplayDraft, normalizeQueryPresentation } from "../query";
import { parseBlockPos, type QueryRoute } from "../routeTypes";
import { blockPositionRef } from "../document";
import { bindingOwner, readOwned, writeOwned, type WriteOwner } from "../owned";
import { dismissToast, pushToastUnique } from "../toasts";
import { isSinglePaneShell } from "../viewportClass";
import { installSessionPersistence } from "../sessionPersistence";
import { mintPdfViewId, sameRoute, type PaneSnapshot, type SerializedTab } from "./router";
import {
  allPaneIds,
  feedPaneId, focusedPaneId, layoutPaneIds, layoutRoot, layoutWindowIds, mainLayoutEpoch, mainRouter, paneRouter,
  resetPaneLayoutToSingle, restorePaneLayout, type LayoutNode,
} from "./panes";
import type { Route } from "../routeTypes";
import type { WindowGeometry } from "../ipc.gen";
import { applySidebarSession, favoritesSectionExpanded, clearLegacyRecentSource, legacyRecentPages, recentSectionExpanded, recentPages, rightSidebar, rightSidebarOpen, sidebarOpen, type SidebarItem, type RecentItem, type SidebarSessionState, sanitizeRecent, setRecentPages } from "../ui";
import { MAIN_WINDOW_ID, MAX_WORKSPACE_WINDOWS } from "../windowRealm";

export type PersistedLayoutNode =
  | {
      kind: "split";
      dir: "row" | "col";
      ratio: number;
      children: [PersistedLayoutNode, PersistedLayoutNode];
    }
  | ({
      kind: "pane";
      paneId: string;
    } & PaneSnapshot);

/** Saved pane and sidebar state. workspaceId names the workspace that produced
 * this session; a different registry active ID can select its parked snapshot
 * during startup recovery. Missing fields retain legacy defaults. */
export interface PersistedSession extends PaneSnapshot {
  workspaceId?: string;
  leftSidebar?: boolean;
  rightSidebar?: boolean;
  rightSidebarItems?: SidebarItem[];
  favoritesSectionExpanded?: boolean;
  recentSectionExpanded?: boolean;
  layout?: PersistedLayoutNode;
  focusedPaneId?: string;
  recentPages?: RecentItem[];
  /** OG-MULTIWINDOW P6: open workspace windows, in opening order. Absent when
   * none is open, so a one-window session is byte-identical to before. */
  windows?: PersistedWindow[];
}

/** A saved window rectangle in logical pixels. The native side re-places it
 * on the monitors present at restore (src-tauri/src/workspace_windows.rs). */
export type { WindowGeometry } from "../ipc.gen";

/** One saved workspace window: its own pane tree (pane ids unique across the
 * whole session), focused pane and last native rectangle. */
export interface PersistedWindow {
  layout: PersistedLayoutNode;
  focusedPaneId?: string;
  geometry?: WindowGeometry;
}

/** A workspace window ready to reopen. */
export interface ParsedWindow {
  layout: LayoutNode;
  snapshots: Map<string, PaneSnapshot>;
  focusedPaneId: string;
  geometry: WindowGeometry | null;
}

/** src/workspaceWindows.ts: the open windows' ids and rectangles, and the
 * doors that close every open window and reopen a saved list. Installed at
 * startup; without it a session carries and restores no windows. */
export interface WorkspaceWindowSession {
  list(): { id: string; geometry: WindowGeometry | null }[];
  closeAll(): void;
  open(windows: ParsedWindow[]): void;
}
let windowSession: WorkspaceWindowSession | undefined;
export function installWorkspaceWindowSession(handlers: WorkspaceWindowSession): () => void {
  windowSession = handlers;
  return () => { if (windowSession === handlers) windowSession = undefined; };
}

let saveTimer: ReturnType<typeof setTimeout> | undefined;
let currentWorkspaceId: string | null = null;
let restoredWorkspaceId: string | null = null;
let restoredSessionPresent: boolean | null = null;
let restoredSessionOwner: WriteOwner | null = null;

/** A readable saved session owns the graph's landing, including a single
 * Journals tab. A rebind retires this evidence; repeated startup probes do not.
 * App/session state only, with no extra persisted fields or graph writes. */
export function hasRestoredSession(): boolean {
  return restoredSessionOwner?.() ?? false;
}
let sessionIntentRevision = 0;
let restoreEvidence: { owner: WriteOwner; snapshot: string; intent: string; present: boolean | null; workspaceId: string | null } | null = null;

function intentToken(): string {
  return JSON.stringify([sessionIntentRevision, ...allPaneIds().map((id) => [id, paneRouter(id).routeIntentRevision()])]);
}

// Initial layout records zero where an unpositioned view had no scroll offset.
// Both mean the top; only an actual position change should veto recovery.
function sessionSnapshotToken(): string {
  return JSON.stringify(buildPersistedSession(), (key, value) =>
    key === "scrolls" ? value.map((offset: number | null) => offset ?? 0) : value);
}

export function setSessionWorkspaceId(id: string | null): void { currentWorkspaceId = id; }
export function discardWorkspaceRestoreEvidence(): void { restoreEvidence = null; restoredWorkspaceId = null; restoredSessionPresent = null; }

/** Capture one startup recovery decision before the registry read and clear the
 * session's workspace ID until a registry is installed. On landing,
 * a live route or session intent always wins over a parked workspace, including
 * when its serialized snapshot has returned to the same value. A refused parked
 * recovery is shown to the user. Cost is one session snapshot at each boundary;
 * malformed parked sessions reject. */
export function prepareWorkspaceRecovery(): (activeId: string, parked: PersistedSession) => PersistedSession {
  const evidence = restoreEvidence;
  restoreEvidence = null;
  const beforeClear = sessionSnapshotToken();
  const beforeClearIntent = intentToken();
  const intervened = !!evidence && (!evidence.owner() || evidence.snapshot !== beforeClear || evidence.intent !== beforeClearIntent);
  setSessionWorkspaceId(null);
  const startSnapshot = sessionSnapshotToken();
  const startIntent = intentToken();
  return (activeId, parked) => {
    const changed = sessionSnapshotToken() !== startSnapshot || intentToken() !== startIntent
      || intervened;
    const wantsParked = !!evidence && (evidence.present === false || !!evidence.workspaceId && evidence.workspaceId !== activeId);
    if (changed && wantsParked) {
      pushToastUnique(msg("session-live-changes-were-kept-workspace-recovery-was-skipped"), "warn"); // a decision, not a failure
      return buildPersistedSession();
    }
    if (wantsParked) {
      const parsed = parsePersistedSession(JSON.stringify(parked));
      if (!parsed) throw new Error("The active workspace snapshot is invalid");
      applyParsedSession(parsed);
      // A missing registry is synthesized as a fresh Journals landing. Only
      // recovered navigation should displace home in that no-session case.
      if (!pristineDefault()) restoredSessionOwner = bindingOwner();
      scheduleSessionSave();
    }
    return buildPersistedSession();
  };
}

function validRoute(r: unknown, seenViewIds: Set<string>): Route | null {
  if (!r || typeof r !== "object") return null;
  const o = r as Record<string, unknown>;
  if (o.kind === "journals") return { kind: "journals" };
  if (o.kind === "conflicts") return { kind: "conflicts" };
  if (o.kind === "all-pages") return { kind: "all-pages" };
  if (o.kind === "namespaces") return { kind: "namespaces" };
  if (o.kind === "all-graphs") return { kind: "all-graphs" };
  if (o.kind === "query") {
    const presentation = normalizeQueryPresentation(o.presentation);
    if (!(typeof o.id === "string" && o.id.length > 0 && o.id.length <= 128
      && (o.sourceKind === "search" || o.sourceKind === "dsl")
      && typeof o.source === "string" && o.source.length <= 65_536
      && presentation)) return null;
    // A malformed OPTIONAL field costs only that field: the tab (and its history
    // entry) survives, and a bad membership mode is dropped, never widened.
    const optional: Partial<QueryRoute> = {};
    const scope = o.pageMatchScope === undefined ? null : normalizeFriendlyPageMatchScope(o.pageMatchScope);
    if (scope) optional.pageMatchScope = scope;
    if (o.resultKinds === "pages-and-blocks") optional.resultKinds = o.resultKinds;
    for (const key of ["pagePresentation", "blockPresentation"] as const) {
      const value = o[key] === undefined ? null : normalizeQueryPresentation(o[key]);
      if (value) optional[key] = value;
    }
    for (const key of ["pageDisplay", "blockDisplay"] as const) {
      const value = o[key] === undefined ? null : normalizeQueryDisplayDraft(o[key]);
      if (value) optional[key] = value;
    }
    return { kind: "query", id: o.id, sourceKind: o.sourceKind, source: o.source, presentation, ...optional };
  }
  if (o.kind === "invalid") {
    const detail = o.message;
    if (typeof o.title !== "string" || !o.title || o.title.length > 256
      || typeof detail !== "string" || !detail || detail.length > 4096) return null;
    return { kind: "invalid", title: o.title, message: detail };
  }
  if (o.kind === "pdf") {
    const malformed = !(typeof o.viewId === "string" && o.viewId.length > 0 && o.viewId.length <= 128
      && typeof o.filename === "string" && o.filename.length > 0 && o.filename.length <= 4096
      && typeof o.label === "string" && o.label.length <= 4096
      && (o.page === undefined || (Number.isSafeInteger(o.page) && Number(o.page) > 0 && Number(o.page) <= 5000))
      && (o.scale === undefined || (typeof o.scale === "number" && Number.isFinite(o.scale)
        && o.scale >= 0.05 && o.scale <= 20)));
    if (malformed) return { kind: "invalid", get title() { return t("session-unavailable-pdf"); },
      message: "This saved PDF tab is malformed and was not opened." };
    const viewId = seenViewIds.has(o.viewId as string) ? mintPdfViewId(seenViewIds) : o.viewId as string;
    seenViewIds.add(viewId);
    return { kind: "pdf", viewId, filename: o.filename as string, label: o.label as string,
      ...(o.page !== undefined ? { page: Number(o.page) } : {}),
      ...(o.scale !== undefined ? { scale: Number(o.scale) } : {}) };
  }
  if (o.kind === "written") {
    if (typeof o.text !== "string" || !o.text.trim() || o.text.length > 4096 || isGuideRouteName(o.text)
      || o.path !== undefined || o.block !== undefined || o.blockPos !== undefined) return null;
    return { kind: "written", text: o.text };
  }
  if (o.kind !== "page" || typeof o.name !== "string" || o.name.length > 4096
    || (o.pageKind !== "journal" && o.pageKind !== "page")) return null;
  if (o.path !== undefined && (typeof o.path !== "string" || o.path.length > 4096)) return null;
  if (o.block !== undefined && (typeof o.block !== "string" || o.block.length > 4096)) return null;
  const blockPos = parseBlockPos(o.blockPos);
  if (o.blockPos !== undefined && !blockPos) return null;
  return {
    kind: "page", name: o.name, pageKind: o.pageKind,
    ...(o.path ? { path: o.path } : {}),
    ...(o.block ? { block: o.block } : {}),
    ...(o.block && blockPos ? { blockPos } : {}),
  };
}

/** A saved tab's parent link (GH #704): an index of an EARLIER tab of the same
 * snapshot, else none. Anything else is device input from another build or a
 * sync tool and makes the tab a root; it never refuses the session. */
function savedParentIndex(raw: unknown, index: number): number | undefined {
  return typeof raw === "number" && Number.isInteger(raw) && raw >= 0 && raw < index ? raw : undefined;
}

/** Keep the tabs `kept` marks (aligned with the saved array; null = dropped),
 * re-pointing every parent link at the kept tab's new index. A child of a
 * dropped tab moves up to the dropped tab's own parent, as a closed parent's
 * children do; the router re-checks the tree (T1/T2) when it restores. */
function compactTabs(saved: readonly (Partial<SerializedTab> | null | undefined)[], kept: readonly (SerializedTab | null)[]): SerializedTab[] {
  const out: SerializedTab[] = [];
  const newIndex: (number | undefined)[] = [];
  const effective: (number | undefined)[] = []; // new index a child of saved tab i points at
  kept.forEach((tab, i) => {
    const p = savedParentIndex(saved[i]?.parent, i);
    const parent = p === undefined ? undefined : effective[p];
    if (tab) {
      const { parent: _old, collapsed, ...base } = tab;
      newIndex[i] = out.length;
      out.push({ ...base, ...(parent !== undefined ? { parent } : {}), ...(collapsed === true ? { collapsed: true as const } : {}) });
    }
    effective[i] = newIndex[i] ?? parent;
  });
  return out;
}

function parseSnapshotValue(raw: unknown, seenViewIds: Set<string>): PaneSnapshot | null {
  const s = raw as Partial<PaneSnapshot> | null | undefined;
  if (!s || !Array.isArray(s.tabs)) return null;
  const saved = s.tabs as (Partial<SerializedTab> | null | undefined)[];
  const kept = saved.map((t): SerializedTab | null => {
    if (!t || !Array.isArray(t.history) || !t.history.length) return null;
    const history = t.history.map((route) => validRoute(route, seenViewIds)).filter((route): route is Route => !!route);
    if (!history.length) return null;
    return {
      history,
      pos: Math.min(Math.max(0, t.pos ?? 0), history.length - 1),
      pinned: !!t.pinned,
      ...(t.collapsed === true ? { collapsed: true as const } : {}),
    };
  });
  const tabs = compactTabs(saved, kept);
  if (!tabs.length) return null;
  return {
    tabs,
    activeIndex: Math.min(Math.max(0, s.activeIndex ?? 0), tabs.length - 1),
    scrolls: Array.isArray(s.scrolls)
      ? s.scrolls.map((x) => (typeof x === "number" && x > 0 ? x : null))
      : undefined,
  };
}

function currentRoute(t: SerializedTab): Route {
  return t.history[Math.min(Math.max(0, t.pos | 0), t.history.length - 1)];
}

function previousPageRoute(t: SerializedTab): Route | null {
  for (let i = t.pos - 1; i >= 0; i--) {
    const r = t.history[i];
    if (r?.kind === "page") return r;
  }
  for (const r of t.history) {
    if (r?.kind === "page") return r;
  }
  return null;
}

function sanitizeJournals(snapshot: PaneSnapshot, journalsSeen: { value: boolean }): PaneSnapshot | null {
  const kept: (SerializedTab | null)[] = [];
  const scrolls: (number | null)[] = [];
  let activeIndex = 0;
  snapshot.tabs.forEach((tab, i) => {
    kept.push(null);
    const active = currentRoute(tab);
    let next = tab;
    if (active.kind === "journals") {
      if (journalsSeen.value) {
        const repl = previousPageRoute(tab);
        if (!repl) return;
        const history = [...tab.history];
        history[tab.pos] = repl;
        next = { ...tab, history };
      } else {
        journalsSeen.value = true;
      }
    }
    if (i === snapshot.activeIndex) activeIndex = scrolls.length;
    kept[i] = next;
    scrolls.push(snapshot.scrolls?.[i] ?? null);
  });
  const tabs = compactTabs(snapshot.tabs, kept);
  if (!tabs.length) return null;
  return { tabs, activeIndex: Math.min(activeIndex, tabs.length - 1), scrolls };
}

/** Restore bounds for a persisted pane layout (og C, I-22). A session or
 * workspace blob is device input that another build or a sync tool may have
 * written; a split nested past the depth bound, or any node past the node budget
 * (a full binary layout of 64 panes), is dropped like any other malformed node,
 * so the shallow panes still restore and the recursion depth and snapshot work
 * stay bounded whatever the input. */
const MAX_LAYOUT_DEPTH = 32;
const MAX_LAYOUT_NODES = 2 * 64 - 1;

function parseLayoutNode(
  raw: unknown,
  snapshots: Map<string, PaneSnapshot>,
  journalsSeen: { value: boolean },
  seenViewIds: Set<string>,
  depth = 0,
  visited = { nodes: 0 },
): LayoutNode | null {
  if (!raw || typeof raw !== "object") return null;
  if (depth > MAX_LAYOUT_DEPTH || ++visited.nodes > MAX_LAYOUT_NODES) return null;
  const o = raw as Record<string, unknown>;
  if (o.kind === "pane") {
    const paneId = typeof o.paneId === "string" && o.paneId ? o.paneId : null;
    if (!paneId) return null;
    const snap = parseSnapshotValue(o, seenViewIds);
    if (!snap) return null;
    const sanitized = sanitizeJournals(snap, journalsSeen);
    if (!sanitized) return null;
    snapshots.set(paneId, sanitized);
    return { kind: "pane", paneId };
  }
  if (o.kind === "split") {
    if (o.dir !== "row" && o.dir !== "col") return null;
    const children = Array.isArray(o.children) ? o.children : [];
    const a = parseLayoutNode(children[0], snapshots, journalsSeen, seenViewIds, depth + 1, visited);
    const b = parseLayoutNode(children[1], snapshots, journalsSeen, seenViewIds, depth + 1, visited);
    if (a && b) {
      const ratio = typeof o.ratio === "number" ? Math.min(0.85, Math.max(0.15, o.ratio)) : 0.5;
      return { kind: "split", dir: o.dir, ratio, children: [a, b] };
    }
    return a ?? b;
  }
  return null;
}

/** A route as a session stores it. A zoomed ID-less block is saved by position
 * (its runtime key is only a locator and may denote another block after a
 * restart); navigation never writes an `id::` to make it durable. */
function persistedRoute(r: Route): Route {
  if (r.kind === "page" && r.day !== undefined) {
    const { day: _day, proposed, path, ...route } = r;
    r = proposed ? route : { ...route, path };
  }
  if (r.kind !== "page" || !r.block) return r;
  const ref = blockPositionRef({
    uuid: r.block, page: r.name, pageKind: r.pageKind,
    ...(r.path ? { path: r.path } : {}),
    ...(r.blockPos ? { blockPos: r.blockPos } : {}),
  });
  if (ref.uuid === r.block && ref.blockPos === r.blockPos) return r;
  const { blockPos: _drop, ...rest } = r;
  return { ...rest, block: ref.uuid, ...(ref.blockPos ? { blockPos: [...ref.blockPos] } : {}) };
}

function persistedSnapshot(snapshot: PaneSnapshot): PaneSnapshot {
  return { ...snapshot, tabs: snapshot.tabs.map((tab) => ({ ...tab, history: tab.history.map(persistedRoute) })) };
}

function persistedSidebarItem(item: SidebarItem): SidebarItem {
  if (item.kind !== "block") return persistedCard(item);
  const ref = blockPositionRef({
    uuid: item.uuid, page: item.page, pageKind: item.pageKind,
    ...(item.path ? { path: item.path } : {}),
    ...(item.blockPos ? { blockPos: item.blockPos } : {}),
  });
  if (ref.uuid === item.uuid && ref.blockPos === item.blockPos) return item;
  const { blockPos: _drop, ...rest } = item;
  return { ...rest, uuid: ref.uuid, ...(ref.blockPos ? { blockPos: [...ref.blockPos] } : {}) };
}

function serializeLayout(node: LayoutNode): PersistedLayoutNode {
  if (node.kind === "pane") {
    return { kind: "pane", paneId: node.paneId, ...persistedSnapshot(paneRouter(node.paneId).snapshot()) };
  }
  return {
    kind: "split",
    dir: node.dir,
    ratio: node.ratio,
    children: [serializeLayout(node.children[0]), serializeLayout(node.children[1])],
  };
}

/** A geometry as saved, or null when any side is not a finite positive-size
 * rectangle (the native side applies the real monitor bounds). */
function sanitizeGeometry(raw: unknown): WindowGeometry | null {
  if (!raw || typeof raw !== "object") return null;
  const g = raw as Record<string, unknown>;
  const values = [g.x, g.y, g.width, g.height];
  if (!values.every((v) => typeof v === "number" && Number.isFinite(v))) return null;
  const [x, y, width, height] = values as number[];
  return width > 0 && height > 0 ? { x, y, width, height } : null;
}

function persistedWindows(): PersistedWindow[] {
  if (!windowSession) return [];
  const owned = new Set(layoutWindowIds());
  return windowSession.list().filter((w) => owned.has(w.id)).map((w) => {
    const geometry = sanitizeGeometry(w.geometry);
    return {
      layout: serializeLayout(layoutRoot(w.id)),
      focusedPaneId: focusedPaneId(w.id),
      ...(geometry ? { geometry } : {}),
    };
  });
}

/** Parse the saved windows (I-22): at most MAX_WORKSPACE_WINDOWS; each pane
 * tree under the same depth/node bounds as the main tree. A malformed window,
 * or one whose pane ids collide with main's or an earlier window's (or name
 * "main"), is dropped; the rest still restore. A bad geometry is dropped and
 * the window opens at the default size. O(saved bytes). */
function parseWindows(raw: unknown, claimed: Set<string>, seenViewIds: Set<string>): ParsedWindow[] {
  if (!Array.isArray(raw)) return [];
  const windows: ParsedWindow[] = [];
  for (const entry of raw.slice(0, MAX_WORKSPACE_WINDOWS)) {
    if (!entry || typeof entry !== "object") continue;
    const o = entry as Record<string, unknown>;
    const snapshots = new Map<string, PaneSnapshot>();
    const views = new Set(seenViewIds);
    const layout = parseLayoutNode(o.layout, snapshots, { value: false }, views);
    if (!layout || !snapshots.size) continue;
    const ids = layoutPaneIds(layout);
    if (ids.includes("main") || ids.some((id) => claimed.has(id))) continue;
    for (const id of ids) claimed.add(id);
    for (const view of views) seenViewIds.add(view);
    const focused = typeof o.focusedPaneId === "string" && ids.includes(o.focusedPaneId) ? o.focusedPaneId : ids[0];
    windows.push({ layout, snapshots, focusedPaneId: focused, geometry: sanitizeGeometry(o.geometry) });
  }
  return windows;
}

/** A single-pane start PRESENTS one saved pane but RETAINS the rest (the other
 * panes, their tabs and the saved focus, and the saved workspace windows), so
 * a narrow or touch start never shrinks what the next session writes: the
 * presentation is temporary, the saved layout is not (D-20261018-W1, review
 * r1). The presented pane's live tabs replace its saved ones on each write.
 * The retained layout is released only by the USER acting on the main pane
 * tree since the restore (`epoch`, see panes.ts mainLayoutEpoch): a split, a
 * close, a dock, a restore or a reset. Panes the app itself adds (a PDF
 * companion) do not release it: the live tree then replaces the presented
 * leaf, so the kept panes are written around it (review r2). */
type RetainedLayout = {
  layout: LayoutNode;
  snapshots: Map<string, PaneSnapshot>;
  presentedId: string;
  focusedPaneId: string;
  windows: ParsedWindow[];
};
let retained: (RetainedLayout & { epoch: number }) | null = null;

function serializeParsedLayout(node: LayoutNode, snapshots: Map<string, PaneSnapshot>, live?: { id: string; snapshot: PaneSnapshot }): PersistedLayoutNode {
  if (node.kind === "pane") {
    const snapshot = live && live.id === node.paneId ? live.snapshot : snapshots.get(node.paneId);
    return { kind: "pane", paneId: node.paneId, ...(snapshot ? persistedSnapshot(snapshot) : {}) } as PersistedLayoutNode;
  }
  return {
    kind: "split",
    dir: node.dir,
    ratio: node.ratio,
    children: [serializeParsedLayout(node.children[0], snapshots, live), serializeParsedLayout(node.children[1], snapshots, live)],
  };
}

function retainedForWrite(): RetainedLayout | null {
  if (!retained) return null;
  const ids = layoutPaneIds(layoutRoot(MAIN_WINDOW_ID));
  if (retained.epoch !== mainLayoutEpoch() || !ids.includes("main")) { retained = null; return null; }
  return retained;
}

/** The retained layout with the live main tree standing where the presented
 * pane was. Live pane ids are kept unless they collide with a kept pane; the
 * presented pane keeps its saved id. */
function serializeRetained(keep: RetainedLayout): PersistedLayoutNode {
  const live = layoutRoot(MAIN_WINDOW_ID);
  if (live.kind === "pane") {
    return serializeParsedLayout(keep.layout, keep.snapshots, { id: keep.presentedId, snapshot: mainRouter().snapshot() });
  }
  const taken = new Set(layoutPaneIds(keep.layout));
  const rename = new Map<string, string>([["main", keep.presentedId]]);
  let n = 0;
  for (const id of layoutPaneIds(live)) {
    if (rename.has(id)) continue;
    let next = id;
    while (taken.has(next)) next = `pane-r${n++}`;
    taken.add(next);
    rename.set(id, next);
  }
  const liveTree = (node: LayoutNode): PersistedLayoutNode =>
    node.kind === "pane"
      ? { kind: "pane", paneId: rename.get(node.paneId) ?? node.paneId, ...persistedSnapshot(paneRouter(node.paneId).snapshot()) }
      : { kind: "split", dir: node.dir, ratio: node.ratio, children: [liveTree(node.children[0]), liveTree(node.children[1])] };
  const walk = (node: LayoutNode): PersistedLayoutNode =>
    node.kind === "pane"
      ? node.paneId === keep.presentedId
        ? liveTree(live)
        : serializeParsedLayout(node, keep.snapshots)
      : { kind: "split", dir: node.dir, ratio: node.ratio, children: [walk(node.children[0]), walk(node.children[1])] };
  return walk(keep.layout);
}

export function buildPersistedSession(): PersistedSession {
  const ids = layoutPaneIds(layoutRoot(MAIN_WINDOW_ID));
  const focused = focusedPaneId(MAIN_WINDOW_ID);
  const mirrorId = feedPaneId(MAIN_WINDOW_ID) ?? (ids.includes(focused) ? focused : ids[0]) ?? "main";
  const mirror = persistedSnapshot(paneRouter(mirrorId).snapshot());
  const keep = retainedForWrite();
  const liveWindows = persistedWindows();
  const windows = liveWindows.length || !keep ? liveWindows : keep.windows.map((w) => ({
    layout: serializeParsedLayout(w.layout, w.snapshots),
    focusedPaneId: w.focusedPaneId,
    ...(w.geometry ? { geometry: w.geometry } : {}),
  }));
  return {
    ...mirror,
    ...(currentWorkspaceId ? { workspaceId: currentWorkspaceId } : {}),
    leftSidebar: sidebarOpen(),
    rightSidebar: rightSidebarOpen(),
    rightSidebarItems: rightSidebar().map(persistedSidebarItem),
    favoritesSectionExpanded: favoritesSectionExpanded(),
    recentSectionExpanded: recentSectionExpanded(),
    layout: keep
      ? serializeRetained(keep)
      : serializeLayout(layoutRoot(MAIN_WINDOW_ID)),
    focusedPaneId: keep ? keep.focusedPaneId : focused,
    recentPages: recentPages(),
    ...(windows.length ? { windows } : {}),
  };
}

export function parsePersistedSession(raw: string): {
  layout: LayoutNode;
  snapshots: Map<string, PaneSnapshot>;
  focusedPaneId: string;
  sidebar: SidebarSessionState;
  recent: RecentItem[];
  windows: ParsedWindow[];
  /** Set by a single-pane start that presented fewer panes than were saved. */
  retained?: RetainedLayout;
} | null {
  try {
    const s = JSON.parse(raw) as PersistedSession;
    const sidebar = {
      left: s.leftSidebar,
      right: s.rightSidebar,
      items: s.rightSidebarItems,
      favoritesExpanded: s.favoritesSectionExpanded,
      recentExpanded: s.recentSectionExpanded,
    };
    const recent = s.recentPages === undefined ? legacyRecentPages() : sanitizeRecent(s.recentPages);
    const singlePane = isSinglePaneShell();
    const seenViewIds = new Set<string>();
    if (s.layout && !singlePane) {
      const snapshots = new Map<string, PaneSnapshot>();
      const layout = parseLayoutNode(s.layout, snapshots, { value: false }, seenViewIds);
      if (layout && snapshots.size) {
        return {
          layout,
          snapshots,
          focusedPaneId: typeof s.focusedPaneId === "string" ? s.focusedPaneId : "main",
          sidebar,
          recent,
          windows: parseWindows(s.windows, new Set(layoutPaneIds(layout)), seenViewIds),
        };
      }
    }
    if (s.layout && singlePane) {
      const snapshots = new Map<string, PaneSnapshot>();
      const parsed = parseLayoutNode(s.layout, snapshots, { value: false }, seenViewIds);
      if (parsed && snapshots.size) {
        const feedId =
          [...snapshots].find(([, snap]) =>
            sameRoute(currentRoute(snap.tabs[snap.activeIndex]), { kind: "journals" })
          )?.[0] ?? [...snapshots.keys()][0];
        const savedWindows = parseWindows(s.windows, new Set(layoutPaneIds(parsed)), seenViewIds);
        return {
          layout: { kind: "pane", paneId: "main" },
          snapshots: new Map([["main", snapshots.get(feedId)!]]),
          focusedPaneId: "main",
          sidebar,
          recent,
          windows: [], // the single-pane shell opens no workspace windows now
          ...(snapshots.size > 1 || savedWindows.length
            ? {
                retained: {
                  layout: parsed,
                  snapshots,
                  presentedId: feedId,
                  focusedPaneId: typeof s.focusedPaneId === "string" && snapshots.has(s.focusedPaneId) ? s.focusedPaneId : feedId,
                  windows: savedWindows,
                },
              }
            : {}),
        };
      }
    }
    const legacy = parseSnapshotValue(s, seenViewIds);
    if (!legacy) return null;
    return {
      layout: { kind: "pane", paneId: "main" },
      snapshots: new Map([["main", legacy]]),
      focusedPaneId: "main",
      sidebar,
      recent,
      windows: singlePane ? [] : parseWindows(s.windows, new Set(["main"]), seenViewIds),
      ...(singlePane
        ? (() => {
            const savedWindows = parseWindows(s.windows, new Set(["main"]), seenViewIds);
            return savedWindows.length
              ? { retained: { layout: { kind: "pane", paneId: "main" } as LayoutNode, snapshots: new Map([["main", legacy]]), presentedId: "main", focusedPaneId: "main", windows: savedWindows } }
              : {};
          })()
        : {}),
    };
  } catch {
    return null;
  }
}

function pristineDefault(): boolean {
  if (layoutWindowIds().length > 1) return false;
  const ids = layoutPaneIds(layoutRoot(MAIN_WINDOW_ID));
  if (ids.length !== 1 || ids[0] !== "main") return false;
  const snap = mainRouter().snapshot();
  return snap.tabs.length === 1 && snap.tabs[0].history.length === 1 && snap.tabs[0].history[0].kind === "journals";
}

export function applyParsedSession(parsed: NonNullable<ReturnType<typeof parsePersistedSession>>) {
  // The open windows go first: their pane ids must not block the main tree.
  windowSession?.closeAll();
  applySidebarSession(parsed.sidebar);
  setRecentPages(parsed.recent);
  if (parsed.layout.kind === "pane" && parsed.layout.paneId === "main") {
    resetPaneLayoutToSingle(parsed.snapshots.get("main"));
  } else {
    restorePaneLayout(parsed.layout, parsed.snapshots, parsed.focusedPaneId);
  }
  windowSession?.open(parsed.windows);
  retained = parsed.retained ? { ...parsed.retained, epoch: mainLayoutEpoch() } : null;
}

let sessionSaveFailure: { id: number; message: string } | null = null;

/** A window whose graph binding does not exist yet (Welcome screen, or the
 *  launch load still running) has no session file to write: `save_session`
 *  would refuse with `no graph loaded for window …`/`missing-graph-binding`,
 *  a transient startup state rather than a failure (OG-TOAST T2 sweep). The
 *  bound graph's first save carries the live state. */
const windowUnbound = () => backend().graphBindingGeneration() === 0;

function reportSessionSaveFailure(error: unknown): void {
  const message = renderEnglish(msg("session-save-failed", { detail: String(error) }));
  const priorMessage = sessionSaveFailure?.message;
  if (sessionSaveFailure && priorMessage !== message) dismissToast(sessionSaveFailure.id);
  sessionSaveFailure = {
    id: pushToastUnique(msg("session-save-failed", { detail: String(error) }), "error", { sticky: true, action: { label: msg("session-retry"), run: () => { void flushSession().catch(() => console.error("Session retry failed")); } } }),
    message,
  };
}

function clearSessionSaveFailure(): void {
  if (sessionSaveFailure) dismissToast(sessionSaveFailure.id);
  sessionSaveFailure = null;
}

/** Cancel a scheduled save and write the current session. A write failure shows
 * one Retry toast and rejects; stale graph ownership also rejects. Completion
 * certifies persistence for the current graph. Cost follows session bytes and backend latency. */
export async function flushSession(): Promise<void> {
  sessionIntentRevision++;
  const owner = bindingOwner();
  clearTimeout(saveTimer);
  if (windowUnbound()) return;
  try {
    const result = await writeOwned(owner, backend().saveSession(JSON.stringify(buildPersistedSession())));
    if (result.kind !== "current") throw new Error("Graph changed during session save");
    clearLegacyRecentSource(); clearSessionSaveFailure();
  } catch (error) {
    if (owner()) reportSessionSaveFailure(error);
    throw error;
  }
}

export function scheduleSessionSave() {
  sessionIntentRevision++;
  const owner = bindingOwner();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    if (!owner() || windowUnbound()) return;
    void writeOwned(owner, backend().saveSession(JSON.stringify(buildPersistedSession())))
      .then((result) => { if (result.kind === "current") { clearLegacyRecentSource(); clearSessionSaveFailure(); } })
      .catch(reportSessionSaveFailure);
  }, 150);
}

/** Best-effort load of this graph's saved session; never rejects. Saved tabs,
 * layout, sidebar and recents apply together only while the UI is the pristine
 * one-pane Journals default and no route or session intent changed during the
 * read. Initial layout at scroll zero is unchanged from an unset offset.
 * A missing file restores legacy recents; invalid or unreadable data
 * leaves the live UI. Load failure, graph change, or a live change skips registry
 * initialization. Otherwise registry initialization may apply its parked active
 * workspace and schedule a save; a refused recovery or registry error shows a
 * toast. Backend loads may migrate legacy session/registry files. Cost follows
 * session and registry bytes; recovery may write the session file. */
export async function restoreSession(): Promise<void> {
  const owner = bindingOwner();
  discardWorkspaceRestoreEvidence();
  const initialSession = sessionSnapshotToken();
  const initialIntent = intentToken();
  const mayApply = () => owner() && sessionSnapshotToken() === initialSession && intentToken() === initialIntent;
  let initializeRegistry = true;
  try {
    let raw: string | null = null;
    try {
      const result = await readOwned(owner, backend().loadSession());
      if (result.kind === "stale") return;
      raw = result.value;
    } catch (error) {
      if (owner()) reportUiFailure("session-read", error);
      initializeRegistry = false;
      return;
    }
    if (!mayApply()) { initializeRegistry = false; return; }
    if (!raw) {
      restoredSessionPresent = false;
      setRecentPages(legacyRecentPages());
      return;
    }
    restoredSessionPresent = true;
    try {
      const id = (JSON.parse(raw) as PersistedSession).workspaceId;
      restoredWorkspaceId = typeof id === "string" && id.length > 0 && id.length <= 128 ? id : null;
    } catch { /* invalid session is handled below */ }
    const parsed = parsePersistedSession(raw);
    if (!parsed) return;
    // The early main.tsx probe may already have restored these tabs. They still
    // win over :default-home when there is nothing to apply a second time.
    restoredSessionOwner = owner;
    if (!pristineDefault()) return;
    applyParsedSession(parsed);
  } finally {
    // The registry is graph-scoped, so the early pre-bind restore may fail and
    // the post-bind restore in graph.ts retries it. Keep startup best-effort just
    // like the existing session restore; a bad registry must not block the app.
    try {
      if (!initializeRegistry) return;
      restoreEvidence = { owner, snapshot: sessionSnapshotToken(), intent: intentToken(), present: restoredSessionPresent, workspaceId: restoredWorkspaceId };
      const { initializeWorkspaces } = await import("../workspaces");
      if (!owner()) return;
      await initializeWorkspaces();
    } catch (error) {
      if (owner()) pushToastUnique(msg("session-could-not-restore-workspaces", { error: String(error) }), "error");
    }
  }
}

/** Loading the workspace registry connects the router and UI to the same store. */
export function installWorkspacePersistence() {
  const store = { schedule: scheduleSessionSave, flush: flushSession, restore: restoreSession };
  installSessionPersistence(store);
  return store;
}

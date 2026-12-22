import type { LayoutNode } from "./panes";
import type { NavDirection } from "./navProtocol";

export type PaneEdgeSide = "left" | "right" | "top" | "bottom";

// The direction vocabulary IS the shared nav protocol's (ADR 0034): pane-select
// and sheet cell selection speak the same spatial language by construction.
export type PaneDirection = NavDirection;

export interface Rect { x: number; y: number; w: number; h: number }
export interface PaneRect { paneId: string; rect: Rect }
export interface SeamRect { path: number[]; dir: "row" | "col"; rect: Rect }
export interface EdgeRect { side: PaneEdgeSide; rect: Rect }
export interface PaneEdgeRect { paneId: string; side: PaneEdgeSide; rect: Rect }
export interface PaneGeometry { panes: PaneRect[]; seams: SeamRect[]; edges: EdgeRect[]; paneEdges: PaneEdgeRect[] }

const ROOT_RECT: Rect = { x: 0, y: 0, w: 1, h: 1 };
const EPS = 1e-9;

export function computePaneGeometry(root: LayoutNode, rect: Rect = ROOT_RECT): PaneGeometry {
  const panes: PaneRect[] = [];
  const seams: SeamRect[] = [];

  const walk = (node: LayoutNode, box: Rect, path: number[]) => {
    if (node.kind === "pane") {
      panes.push({ paneId: node.paneId, rect: box });
      return;
    }

    if (node.dir === "row") {
      const leftW = box.w * node.ratio;
      const seamX = box.x + leftW;
      seams.push({ path, dir: node.dir, rect: { x: seamX, y: box.y, w: 0, h: box.h } });
      walk(node.children[0], { x: box.x, y: box.y, w: leftW, h: box.h }, [...path, 0]);
      walk(node.children[1], { x: seamX, y: box.y, w: box.w - leftW, h: box.h }, [...path, 1]);
      return;
    }

    const topH = box.h * node.ratio;
    const seamY = box.y + topH;
    seams.push({ path, dir: node.dir, rect: { x: box.x, y: seamY, w: box.w, h: 0 } });
    walk(node.children[0], { x: box.x, y: box.y, w: box.w, h: topH }, [...path, 0]);
    walk(node.children[1], { x: box.x, y: seamY, w: box.w, h: box.h - topH }, [...path, 1]);
  };

  walk(root, rect, []);

  // EVERY side of every pane is a target — splitting it splits just that pane
  // on that side, at that pane's extent. Internal sides matter too: in a
  // 3-column layout the middle-top pane's right side splits ONLY that pane
  // (its height), while the seam at the same coordinate inserts a full-height
  // column (Martin's Jul 8 follow-up #2). Where a segment coincides exactly
  // with a seam, the seam shadows it by rank — same split either way.
  const paneEdges: PaneEdgeRect[] = [];
  for (const p of panes) {
    const r = p.rect;
    paneEdges.push({ paneId: p.paneId, side: "left", rect: { x: r.x, y: r.y, w: 0, h: r.h } });
    paneEdges.push({ paneId: p.paneId, side: "right", rect: { x: r.x + r.w, y: r.y, w: 0, h: r.h } });
    paneEdges.push({ paneId: p.paneId, side: "top", rect: { x: r.x, y: r.y, w: r.w, h: 0 } });
    paneEdges.push({ paneId: p.paneId, side: "bottom", rect: { x: r.x, y: r.y + r.h, w: r.w, h: 0 } });
  }

  return {
    panes,
    seams,
    paneEdges,
    edges: [
      { side: "left", rect: { x: rect.x, y: rect.y, w: 0, h: rect.h } },
      { side: "right", rect: { x: rect.x + rect.w, y: rect.y, w: 0, h: rect.h } },
      { side: "top", rect: { x: rect.x, y: rect.y, w: rect.w, h: 0 } },
      { side: "bottom", rect: { x: rect.x, y: rect.y + rect.h, w: rect.w, h: 0 } },
    ],
  };
}

const center = (rect: Rect) => ({ x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 });

/** The candidates whose centre lies in `dir` from `from`'s, nearest first: by distance along the direction,
 * then across it, then by `tie`. The one answer for pane focus, pane moves and pane selection. */
export function inDirection<T extends { rect: Rect }>(from: Rect, candidates: readonly T[], dir: PaneDirection, tie: (a: T, b: T) => number): T[] {
  const c0 = center(from), horizontal = dir === "left" || dir === "right", sign = dir === "left" || dir === "up" ? -1 : 1;
  return candidates.map((candidate) => {
    const c = center(candidate.rect), dx = c.x - c0.x, dy = c.y - c0.y;
    return { candidate, along: sign * (horizontal ? dx : dy), across: Math.abs(horizontal ? dy : dx) };
  }).filter(({ along }) => along > EPS)
    .sort((a, b) => Math.abs(a.along - b.along) > EPS ? a.along - b.along
      : Math.abs(a.across - b.across) > EPS ? a.across - b.across : tie(a.candidate, b.candidate))
    .map(({ candidate }) => candidate);
}

export function nearestPane(root: LayoutNode, sourcePaneId: string, exclude = sourcePaneId): string | null {
  const geom = computePaneGeometry(root);
  const source = geom.panes.find((p) => p.paneId === sourcePaneId) ?? geom.panes[0];
  if (!source) return null;
  const from = center(source.rect);
  const candidates = geom.panes
    .filter((p) => p.paneId !== exclude)
    .map((p) => {
      const c = center(p.rect);
      const dx = c.x - from.x;
      const dy = c.y - from.y;
      return { paneId: p.paneId, distance: dx * dx + dy * dy };
    })
    .sort((a, b) => a.distance - b.distance || a.paneId.localeCompare(b.paneId));
  return candidates[0]?.paneId ?? null;
}

export function nearestPaneInDirection(root: LayoutNode, sourcePaneId: string, dir: PaneDirection): string | null {
  const geom = computePaneGeometry(root);
  const source = geom.panes.find((p) => p.paneId === sourcePaneId);
  if (!source) return null;
  return inDirection(source.rect, geom.panes.filter((p) => p.paneId !== sourcePaneId), dir,
    (a, b) => a.paneId.localeCompare(b.paneId))[0]?.paneId ?? null;
}

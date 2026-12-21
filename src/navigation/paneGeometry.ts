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

function center(rect: Rect): { x: number; y: number } {
  return { x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 };
}

function isAhead(from: { x: number; y: number }, to: { x: number; y: number }, dir: PaneDirection): boolean {
  switch (dir) {
    case "left": return to.x < from.x - EPS;
    case "right": return to.x > from.x + EPS;
    case "up": return to.y < from.y - EPS;
    case "down": return to.y > from.y + EPS;
  }
}

function primaryDistance(from: { x: number; y: number }, to: { x: number; y: number }, dir: PaneDirection): number {
  return dir === "left" || dir === "right" ? Math.abs(to.x - from.x) : Math.abs(to.y - from.y);
}

function crossDistance(from: { x: number; y: number }, to: { x: number; y: number }, dir: PaneDirection): number {
  return dir === "left" || dir === "right" ? Math.abs(to.y - from.y) : Math.abs(to.x - from.x);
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
  const from = center(source.rect);
  const candidates = geom.panes
    .filter((p) => p.paneId !== sourcePaneId)
    .map((p) => ({ paneId: p.paneId, c: center(p.rect) }))
    .filter((p) => isAhead(from, p.c, dir))
    .sort((a, b) => {
      const ap = primaryDistance(from, a.c, dir);
      const bp = primaryDistance(from, b.c, dir);
      if (Math.abs(ap - bp) > EPS) return ap - bp;
      const ac = crossDistance(from, a.c, dir);
      const bc = crossDistance(from, b.c, dir);
      if (Math.abs(ac - bc) > EPS) return ac - bc;
      return a.paneId.localeCompare(b.paneId);
    });
  return candidates[0]?.paneId ?? null;
}

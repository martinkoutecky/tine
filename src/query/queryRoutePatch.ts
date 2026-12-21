import { VIEW_KINDS } from "./queryView";
import { normalizeFriendlyPageMatchScope, normalizeQueryDisplayDraft } from "./queryDisplayDraft";
import { registerRouteState, type QueryPresentation, type QueryRoute, type QueryRoutePatch } from "../navigation/leaf";
export type { QueryRoutePatch };

// The pure half of editing a query tab's route (split from router.ts along its seam: it
// reads no router state). `router.ts` re-exports these names.

/** The one reader of a query presentation; null is "unreadable". */
export function normalizeQueryPresentation(value: unknown): QueryPresentation | null {
  return typeof value === "string" && (VIEW_KINDS as readonly string[]).includes(value) ? value as QueryPresentation : null;
}

/** Validate a persisted query route; malformed optional fields drop only themselves. */
export function normalizeQueryRoute(o: Record<string, unknown>): QueryRoute | null {
  const presentation = normalizeQueryPresentation(o.presentation);
  if (!(typeof o.id === "string" && o.id.length > 0 && o.id.length <= 128
    && (o.sourceKind === "search" || o.sourceKind === "dsl")
    && typeof o.source === "string" && o.source.length <= 65_536
    && presentation)) return null;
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

/** The pure half of `updateActiveQuery`: the next route, or null when the patch
 * carries a value this build cannot read and the whole edit is refused. */
export function applyQueryRoutePatch(current: QueryRoute, patch: QueryRoutePatch): QueryRoute | null {
  const next: QueryRoute = { ...current };
  if (Object.hasOwn(patch, "source")) {
    if (typeof patch.source !== "string") return null;
    next.source = patch.source;
  }
  if (Object.hasOwn(patch, "sourceKind")) {
    if (patch.sourceKind !== "search" && patch.sourceKind !== "dsl") return null;
    next.sourceKind = patch.sourceKind;
  }
  if (Object.hasOwn(patch, "presentation")) {
    const presentation = normalizeQueryPresentation(patch.presentation);
    if (!presentation) return null;
    next.presentation = presentation;
  }
  for (const key of ["pageDisplay", "blockDisplay"] as const) {
    if (!Object.hasOwn(patch, key)) continue;
    if (patch[key] === undefined) { delete next[key]; continue; }
    const display = normalizeQueryDisplayDraft(patch[key]);
    if (!display) return null;
    next[key] = display;
  }
  for (const key of ["pagePresentation", "blockPresentation"] as const) {
    if (!Object.hasOwn(patch, key)) continue;
    if (patch[key] === undefined) { delete next[key]; continue; }
    const presentation = normalizeQueryPresentation(patch[key]);
    if (!presentation) return null;
    next[key] = presentation;
  }
  if (Object.hasOwn(patch, "pageMatchScope")) {
    if (patch.pageMatchScope === undefined) delete next.pageMatchScope;
    else {
      const scope = normalizeFriendlyPageMatchScope(patch.pageMatchScope);
      if (!scope) return null;
      next.pageMatchScope = scope;
    }
  }
  return next;
}

registerRouteState("query", { normalize: normalizeQueryRoute, apply: applyQueryRoutePatch });

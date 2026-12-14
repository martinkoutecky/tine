import { navigationTarget } from "./pageIndex";
import { pageTarget, type PageTarget } from "./routeTypes";

export const GUIDE_DISPLAY_PREFIX = "Tine-guide/";

export function isGuideRouteName(name: string): boolean {
  return name.startsWith(GUIDE_DISPLAY_PREFIX);
}

/** Resolve a logical page target to its alias owner. Exact files, journals,
 * and Guide routes retain their identity. O(1) inventory reads. */
export function resolvePageTarget(target: PageTarget): PageTarget {
  if (target.pageKind !== "page" || target.path || isGuideRouteName(target.name)) return target;
  // The declarer's own entry provides the owner's spelling, making this a fixed point.
  let { name, kind } = navigationTarget(target.name);
  if (kind === "page" && name !== target.name) ({ name, kind } = navigationTarget(name));
  return pageTarget({ name, pageKind: kind });
}

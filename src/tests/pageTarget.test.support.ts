import { filePage, writtenPage } from "../routeTypes";
import type { PageKind } from "../types";

export function testPageTarget(target: { name: string; pageKind: PageKind; path?: string }) {
  return target.path ? filePage(target.name, target.pageKind, target.path) : writtenPage(target.name);
}

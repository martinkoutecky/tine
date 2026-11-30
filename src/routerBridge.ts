import type { PageTarget, Route } from "./routeTypes";

type RouterBridge = {
  route(): Route;
  focusBlock(id: string | null): void;
  scheduleSessionSave(): void;
  openPageTarget(target: PageTarget): void;
  resolvePageTarget(target: PageTarget): PageTarget;
};

let bridge: RouterBridge | null = null;
export function installRouterBridge(next: RouterBridge): void { bridge = next; }
export function route(): Route { return bridge?.route() ?? { kind: "journals" }; }
export function focusBlock(id: string | null): void { bridge?.focusBlock(id); }
export function scheduleSessionSave(): void { bridge?.scheduleSessionSave(); }
export function openPageTarget(target: PageTarget): void { bridge?.openPageTarget(target); }
/** router.ts's page-target resolve rule; router.ts is loaded whenever a page can be opened. */
export function resolvePageTarget(target: PageTarget): PageTarget { return bridge!.resolvePageTarget(target); }

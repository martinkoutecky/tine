import type { PageTarget, Route } from "./routeTypes";

type RouterBridge = {
  route(): Route;
  scheduleSessionSave(): void;
  openPageTarget(target: PageTarget): void;
};

let bridge: RouterBridge | null = null;
export function installRouterBridge(next: RouterBridge): void { bridge = next; }
export function route(): Route { return bridge?.route() ?? { kind: "journals" }; }
export function scheduleSessionSave(): void { bridge?.scheduleSessionSave(); }
export function openPageTarget(target: PageTarget): void { bridge?.openPageTarget(target); }

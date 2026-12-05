// The door's contract over generated inputs: every target kind × every destination × the pane options. Each case
// starts from one pane (or two, main focused) showing "Start", runs `open` once, and checks the opened route's
// name and fields, where it landed (pane, tab, active or not, sidebar item) and which pane is focused afterwards.
import { testPageTarget } from "../tests/pageTarget.test.support";
import { afterAll, beforeAll, beforeEach, describe, expect, expectTypeOf, it, vi } from "vitest";
import { backend } from "../backend";
import { installPageIndex } from "../pageIndex";
import { installNameIndex } from "../nameIndex";
import { setGraphMeta } from "../graphSession";
import { loadBrowserCore } from "../browserCore";
import { initParser } from "../render/parse";
import { resetStore } from "../document";
import { setDoc } from "../document/model";
import { resolvePageTarget, tabRoute } from "./router";
import { namedTarget, type PageTarget, type Route } from "../routeTypes";
import * as P from "./panes";
import { rightSidebar, setRightSidebar } from "../ui";
import { setNavReuseTabs } from "../navSettings";
import { setRefClickZoom } from "../copySettings";
import type { PageInventory, PageInventoryEntry } from "../types";
import { open, whereOf, type OpenTarget, type Where } from ".";

const entry = (name: string, target: PageInventoryEntry["target"]): PageInventoryEntry =>
  ({ key: name.toLowerCase().normalize("NFC"), name, is_journal: false, day: null, target });
const inventory = { rev: "1", entries: [
  entry("Real", { kind: "existing", id: "pages/Real.md", others: [] }),
  entry("Short", { kind: "alias", owners: ["pages/Real.md"] }),
  entry("Tine-guide/X", { kind: "alias", owners: ["pages/Real.md"] }),
  // Two files titled Twin/twin; the alias's declarer is the losing spelling, the lookup's winner is "Twin".
  entry("Twin", { kind: "existing", id: "pages/Twin.md", others: ["pages/twin2.md"] }),
  { ...entry("Nick", { kind: "alias", owners: ["pages/twin2.md"] }), link: { name: "twin", kind: "page" } },
] } as PageInventory;

// The table: the name a logical page name opens under (rule 1); every other name opens as given.
const RESOLVED: Record<string, { name: string; path: string }> = {
  Short: { name: "Real", path: "pages/Real.md" },
  Real: { name: "Real", path: "pages/Real.md" },
};
const PAGES: OpenTarget[] = [
  testPageTarget({ name: "Short", pageKind: "page" }),
  testPageTarget({ name: "Real", pageKind: "page" }),
  testPageTarget({ name: "Short", pageKind: "page", path: "pages/Real.md" }),
  testPageTarget({ name: "Tine-guide/X", pageKind: "page" }),
  testPageTarget({ name: "Dec 1st, 2026", pageKind: "page" }),
  testPageTarget({ name: "Dec 1st, 2026", pageKind: "journal", path: "journals/2026_12_01.md" }),
];
const LOADED = "k-b1"; // a loaded block's id, on "Notes" (pages/Notes.md)
const TARGETS: (OpenTarget | string)[] = [...PAGES, ...PAGES.map((p) => ({ ...p, block: "b1" })), LOADED];

type Case = { where: Where; show?: "zoom" | "in-page" | "ref"; zoomSetting?: boolean; split: boolean; router: boolean; source: boolean };
const CASES: Case[] = [];
for (const split of [false, true]) for (const router of split ? [false, true] : [false]) for (const source of split ? [false, true] : [false]) {
  for (const show of ["zoom", "in-page", undefined] as const) CASES.push({ where: "here", show, split, router, source });
  for (const zoomSetting of [false, true]) CASES.push({ where: "here", show: "ref", zoomSetting, split, router, source });
  for (const where of ["tab", "background", "pane", "sidebar"] as const) CASES.push({ where, split, router, source });
}

const short = (r: Route) => r.kind === "page"
  ? `page:${r.name}${r.block ? "#" + r.block : ""}${r.path ? "@" + r.path : ""}` : r.kind;

function reset(split: boolean): string | null {
  setRightSidebar([]);
  P.resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Start", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  if (!split) return null;
  const other = P.splitPane("main", "row", { focusNew: false, snapshot: { tabs: [{ history: [{ kind: "page", name: "B0", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 } })!;
  P.focusPane("main");
  return other;
}

/** What `open` is expected to do, from the rules alone. */
function expected(raw: OpenTarget | string, c: Case, other: string | null) {
  const t: OpenTarget = typeof raw === "string" ? { name: "Notes", pageKind: "page", block: "k-b1", path: "pages/Notes.md" } : raw;
  const logical = t.pageKind === "page" && !t.path && !t.name.startsWith("Tine-guide/");
  const resolved = logical ? RESOLVED[t.name] : undefined;
  const name = resolved?.name ?? t.name;
  const selected = t.path ?? resolved?.path;
  const at = t.path ? `@${t.path}` : "";
  const openedAt = selected ? `@${selected}` : "";
  const inPage = c.show === "in-page" || (c.show === "ref" && !c.zoomSetting);
  // A page target always opens resolved; a block target keeps its name, except an in-page open, which shows
  // the (resolved) page with the block scrolled to.
  const route = !t.block ? `page:${name}${openedAt}` : c.where === "here" && inPage ? `page:${name}${openedAt}` : `page:${t.name}#${t.block}${at}`;
  const sourcePane = c.source ? other! : "main";
  const sitePane = c.router ? other! : "main";
  if (c.where === "sidebar") return { sidebar: t.block ? `block:${t.block}@${t.name}${at}` : `page:${name}${openedAt}`, focused: "main" };
  if (c.where === "here") return { pane: sitePane, tabs: 1, active: 0, route, focused: "main" };
  if (c.where === "tab") return { pane: sitePane, tabs: 2, active: 1, route, focused: "main" };
  if (c.where === "background") return { pane: "main", tabs: 2, active: 0, route, focused: "main" };
  const target = other ? (sourcePane === "main" ? other : "main") : "created";
  return { pane: target, tabs: other ? 2 : 1, active: other ? 1 : 0, route, focused: sourcePane };
}

function observed(c: Case, ex: ReturnType<typeof expected>, before: string[]) {
  if ("sidebar" in ex) {
    const item = rightSidebar()[0];
    const sidebar = !item ? null : item.kind === "page" ? `page:${item.name}${item.path ? "@" + item.path : ""}`
      : item.kind === "block" ? `block:${item.uuid}@${item.page}${item.path ? "@" + item.path : ""}` : item.kind;
    return { sidebar, focused: P.focusedPaneId() };
  }
  const id = ex.pane === "created" ? P.layoutPaneIds().find((p) => !before.includes(p)) : ex.pane;
  const r = P.paneRouter(id!);
  const opened = c.where === "background" ? r.tabs().at(-1)! : r.tabs().find((tab) => tab.id === r.activeId())!;
  return { pane: ex.pane === "created" && id ? "created" : id, tabs: r.tabs().length,
    active: r.tabs().findIndex((tab) => tab.id === r.activeId()), route: short(tabRoute(opened)), focused: P.focusedPaneId() };
}

let fixture: InstanceType<Awaited<ReturnType<typeof loadBrowserCore>>["BrowserGraph"]>;
beforeAll(async () => {
  await initParser();
  const { BrowserGraph } = await loadBrowserCore();
  fixture = new BrowserGraph(["pages/Real.md", "pages/Twin.md"], [
    new TextEncoder().encode("alias:: Short, Tine-guide/X\n\n- body"),
    new TextEncoder().encode("alias:: Nick\n\n- body"),
  ]);
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(1);
  vi.spyOn(backend() as Required<ReturnType<typeof backend>>, "nameSnapshot")
    .mockImplementation(async () => fixture.name_snapshot_json(1n));
  vi.spyOn(backend(), "pageInventory").mockResolvedValue(inventory);
  installPageIndex();
});
afterAll(() => { fixture?.free(); vi.useRealTimers(); vi.restoreAllMocks(); });
beforeEach(async () => {
  vi.useRealTimers();
  setNavReuseTabs(true);
  resetStore();
  setGraphMeta(JSON.parse(fixture.graph_meta_json()));
  installNameIndex();
  await vi.waitFor(() => expect(namedTarget("Short").path).toBe("pages/Real.md"));
  vi.useFakeTimers(); // an in-page open polls for its block to scroll to
  setDoc({
    byId: { [LOADED]: { id: LOADED, raw: "b1", collapsed: false, parent: null, page: "Notes", children: [] } },
    pages: [{ name: "Notes", kind: "page", title: "Notes", preBlock: null, roots: [LOADED], format: "md", readOnly: false, guide: false, id: "pages/Notes.md" }],
    feed: [],
    loaded: true,
  });
});

describe("open(target, where, opts)", () => {
  it("names, places and focuses every target at every destination", () => {
    expectTypeOf<{ name: string; pageKind: "journal" }>().not.toMatchTypeOf<PageTarget>();
    const failures: string[] = [];
    let count = 0;
    for (const target of TARGETS) for (const c of CASES) {
      const other = reset(c.split);
      setRefClickZoom(!!c.zoomSetting);
      const before = P.layoutPaneIds();
      open(target, c.where, {
        ...(c.router ? { router: P.paneRouter(other!) } : {}),
        ...(c.source ? { source: other! } : {}),
        ...(c.show ? { show: c.show } : {}),
      });
      vi.clearAllTimers();
      const ex = expected(target, c, other);
      const got = observed(c, ex, before);
      count++;
      if (JSON.stringify(got) !== JSON.stringify(ex)) failures.push(`${JSON.stringify(target)} ${JSON.stringify(c)}: ${JSON.stringify(got)} != ${JSON.stringify(ex)}`);
    }
    setRefClickZoom(false);
    expect(count).toBe(TARGETS.length * CASES.length);
    expect(failures).toEqual([]);
  });

  it("opens an alias under one name, whoever resolved it first", () => {
    const once = resolvePageTarget(testPageTarget({ name: "Nick", pageKind: "page" }));
    expect(once).toEqual({ name: "Twin", pageKind: "page", path: "pages/Twin.md" });
    expect(resolvePageTarget(once)).toEqual(once);
    reset(false);
    open(testPageTarget({ name: "Nick", pageKind: "page" }), "tab");
    expect(short(tabRoute(P.paneRouter("main").tabs()[1]))).toBe("page:Twin@pages/Twin.md");
  });

  it("passes a block target's explicit absent path to the sidebar, unpinning the old file", () => {
    reset(false);
    setRightSidebar([{ kind: "block", uuid: "b9", page: "Notes", pageKind: "page", path: "pages/old.md", collapsed: true }]);
    open({ name: "Notes", pageKind: "page", block: "b9", path: undefined }, "sidebar");
    const item = rightSidebar()[0];
    expect(item.kind === "block" && item.path).toBeUndefined();
  });

  it("maps a click's modifiers to a destination (GH #283, #438)", () => {
    const ev = (m: Partial<MouseEvent>) => ({ shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...m });
    expect([{}, { shiftKey: true }, { ctrlKey: true }, { metaKey: true }, { altKey: true }, { shiftKey: true, ctrlKey: true },
      { shiftKey: true, altKey: true }, { ctrlKey: true, altKey: true }].map((m) => whereOf(ev(m))))
      .toEqual(["here", "sidebar", "background", "background", "pane", "here", "pane", "pane"]);
  });
});

// The door's contract over generated inputs: every target kind × every destination × the pane options. Each case
// starts from one pane (or two, main focused) showing "Start", runs `open` once, and checks the opened route's
// name and fields, where it landed (pane, tab, active or not, sidebar item) and which pane is focused afterwards.
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { installPageIndex } from "../pageIndex";
import { resetStore } from "../document";
import { setDoc } from "../document/model";
import { tabRoute } from "./router";
import { type Route } from "./routeTypes";
import { canonicalDisplay, fromRow, resolveForPlacement } from "../names";
import * as P from "./panes";
import { rightSidebar, setRightSidebar, type SidebarBlock } from "../ui";
import { setNavReuseTabs } from "../prefs/navSettings";
import { setRefClickZoom } from "../prefs/copySettings";
import type { PageInventoryWire, PageInventoryEntryWire } from "../interface/ipc.gen";
import { open, whereOf, type OpenTarget, type Where } from ".";

const entry = (name: string, target: PageInventoryEntryWire["target"]): PageInventoryEntryWire =>
  ({ key: name.toLowerCase().normalize("NFC"), name, is_journal: false, day: null, target });
const inventory: PageInventoryWire = { unreadable: [], entries: [
  entry("Real", { kind: "existing", id: "pages/Real.md", others: [] }),
  { ...entry("Short", { kind: "alias", owners: ["pages/Real.md"] }), link: { name: "Real", kind: "page" } },
  entry("Tine-guide/X", { kind: "alias", owners: ["pages/Real.md"] }),
  // Two files titled Twin/twin; the alias's declarer is the losing spelling, the lookup's winner is "Twin".
  entry("Twin", { kind: "existing", id: "pages/Twin.md", others: ["pages/twin2.md"] }),
  { ...entry("twin", { kind: "existing", id: "pages/Twin.md", others: ["pages/twin2.md"] }), persisted: { name: "Twin", kind: "page" } },
  { ...entry("Nick", { kind: "alias", owners: ["pages/twin2.md"] }), link: { name: "twin", kind: "page" }, persisted: { name: "Twin", kind: "page" } },
] };

// The table: the name a logical page name opens under (rule 1); every other name opens as given.
const RESOLVED: Record<string, string> = { Short: "Real" };
const PAGES: OpenTarget[] = [
  fromRow({ name: "Short", pageKind: "page" }),
  fromRow({ name: "Real", pageKind: "page" }),
  fromRow({ name: "Short", pageKind: "page", path: "pages/Real.md" }),
  fromRow({ name: "Tine-guide/X", pageKind: "page" }),
  fromRow({ name: "Dec 1st, 2026", pageKind: "journal" }),
];
const LOADED = "k-b1"; // a loaded block's id, on "Notes" (pages/Notes.md)
const DRAFT = "k-d1";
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
  const t: OpenTarget = typeof raw === "string" ? fromRow({ name: "Notes", pageKind: "page", block: "k-b1", path: "pages/Notes.md" }) : raw;
  const logical = t.pageKind === "page" && !t.path && !t.name.startsWith("Tine-guide/");
  const resolved = logical ? RESOLVED[t.name] ?? t.name : t.name;
  const at = t.path ? `@${t.path}` : "";
  const inPage = c.show === "in-page" || (c.show === "ref" && !c.zoomSetting);
  // A page target always opens resolved; a block target keeps its name, except an in-page open, which shows
  // the (resolved) page with the block scrolled to.
  const route = !t.block ? `page:${resolved}${at}` : c.where === "here" && inPage ? `page:${resolved}${at}` : `page:${t.name}#${t.block}${at}`;
  const sourcePane = c.source ? other! : "main";
  const sitePane = c.router ? other! : "main";
  if (c.where === "sidebar") return { sidebar: t.block ? `block:${t.block}@${t.name}${at}` : `page:${resolved}${at}`, focused: "main" };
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

beforeAll(async () => {
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "0", answer: inventory });
  installPageIndex();
  await vi.waitFor(() => expect(canonicalDisplay("Short")).toBe("Real"));
  vi.useFakeTimers(); // an in-page open polls for its block to scroll to; nothing renders here
});
afterAll(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
beforeEach(() => {
  setNavReuseTabs(true);
  resetStore();
  setDoc({
    byId: {
      [LOADED]: { id: LOADED, raw: "b1", collapsed: false, parent: null, page: "Notes", children: [], ...blockNow() },
      [DRAFT]: { id: DRAFT, raw: "Draft text", collapsed: false, parent: null, page: "Draft", children: [], ...blockNow() },
    },
    pages: [
      { name: "Notes", kind: "page", title: "Notes", preBlock: null, roots: [LOADED], format: "md", readOnly: false, guide: false, id: "pages/Notes.md", ...pageNow() },
      { name: "Draft", kind: "page", title: "Draft", preBlock: null, roots: [DRAFT], format: "md", readOnly: false, guide: false, ...pageNow() },
    ],
    feed: [],
    loaded: true,
  });
});

describe("open(target, where, opts)", () => {
  it("names, places and focuses every target at every destination", () => {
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
    const once = resolveForPlacement(fromRow({ name: "Nick", pageKind: "page" }));
    expect(once.name).toBe("Twin");
    expect(resolveForPlacement(once)).toEqual(once);
    reset(false);
    open(fromRow({ name: "Nick", pageKind: "page" }), "tab");
    expect(short(tabRoute(P.paneRouter("main").tabs()[1]))).toBe("page:Twin");
  });

  it("a stored route under a losing spelling opens the winner's page name", () => {
    expect(resolveForPlacement(fromRow({ name: "twin", pageKind: "page" })).name).toBe("Twin");
  });

  it("a block opened in the sidebar takes the opener's address whole", () => {
    const file = "pages/Notes.md";
    const otherFile = "pages/Other.md";
    const notes = { kind: "block", uuid: "b9", page: "Notes", pageKind: "page" } as const;
    const target = { name: notes.page, pageKind: notes.pageKind, block: notes.uuid };
    const openers = [
      { label: "file", target: fromRow({ ...target, path: file }), card: { ...notes, path: file } },
      { label: "undefined", target: fromRow({ ...target, path: undefined }), card: notes },
      { label: "omitted", target: fromRow(target), card: notes },
      { label: "empty", target: fromRow({ ...target, path: "" }), card: notes },
      { label: "position", target: fromRow({ ...target, blockPos: [2] }), card: { ...notes, blockPos: [2] } },
      { label: "loaded", target: LOADED, card: { ...notes, uuid: LOADED, path: file } },
      { label: "fileless loaded", target: DRAFT, card: { ...notes, uuid: DRAFT, page: "Draft" } },
    ] satisfies { label: string; target: OpenTarget | string; card: SidebarBlock }[];
    const heldCards = [
      { label: "none", address: null },
      { label: "same file", address: { path: file } },
      { label: "other file", address: { path: otherFile } },
      { label: "by name", address: {} },
      { label: "old page", address: { page: "Old", path: "pages/Old.md" } },
      { label: "saved position", address: { path: file, blockPos: [0, 1] } },
      { label: "empty file", address: { path: "" } },
    ];
    for (const { label: held, address } of heldCards) {
      for (const { label: opener, target, card } of openers) {
        reset(false);
        const sibling = { kind: "page", name: card.page, pageKind: "page" } as const;
        const byName = { ...sibling };
        const onFile = { ...sibling, path: file };
        const elsewhere = { ...sibling, name: "Elsewhere" };
        setRightSidebar([
          ...(address ? [{ ...notes, page: card.page, uuid: card.uuid, ...address, collapsed: true }] : []),
          byName, onFile, elsewhere,
        ]);
        open(target, "sidebar");
        expect.soft(rightSidebar(), `${held} / ${opener}`).toStrictEqual([
          address ? { ...card, collapsed: false } : card,
          opener === "file" || opener === "loaded" ? onFile : byName,
          elsewhere,
        ]);
      }
    }
  });

  // The one gesture table (GH #283, #438, #207, #1050): rows are gestures, columns the options surfaces pass. A key
  // press has no button and means what the same primary click means; a middle press is a background tab whatever
  // the modifiers and whatever the surface allows.
  it("maps every gesture to a destination, for every option a surface passes", () => {
    const mods = { plain: {}, shift: { shiftKey: true }, ctrl: { ctrlKey: true }, meta: { metaKey: true },
      "ctrl+shift": { shiftKey: true, ctrlKey: true }, alt: { altKey: true }, "alt+shift": { shiftKey: true, altKey: true },
      "ctrl+alt": { ctrlKey: true, altKey: true }, "meta+shift+alt": { metaKey: true, shiftKey: true, altKey: true } };
    const gestures = Object.entries(mods).flatMap(([name, m]) => [
      [`${name} key`, { ...m }], [`${name} click`, { ...m, button: 0 }], [`${name} middle`, { ...m, button: 1 }],
    ] as const);
    const options = [{}, { allows: ["here"] }, { allows: ["here", "pane"] }, { allows: ["here", "background"] },
      { allows: ["here", "background", "pane"] }, { allows: ["here", "background", "sidebar", "pane"] }] as const;
    const table = Object.fromEntries(gestures.map(([name, m]) => [name, options.map((o) =>
      whereOf({ shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...m }, o)).join(" ")]));
    const keyed = {
      plain: "here here here here here here",
      shift: "sidebar here here here here sidebar",
      ctrl: "background here here background background background",
      meta: "background here here background background background",
      "ctrl+shift": "sidebar here here here here sidebar",
      alt: "pane here pane here pane pane",
      "alt+shift": "sidebar here here here here sidebar",
      "ctrl+alt": "pane here pane here pane pane",
      "meta+shift+alt": "sidebar here here here here sidebar",
    };
    const middle = "background background background background background background";
    expect(table).toEqual(Object.fromEntries(Object.entries(keyed).flatMap(([name, row]) => [
      [`${name} key`, row], [`${name} click`, row], [`${name} middle`, middle],
    ])));
  });
});

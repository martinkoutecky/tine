// What a menu, a view, a drop or a fold was opened on is that block or nothing, whatever another program does to its
// file. Every key here comes from the core itself (`corePage`).
import { readNow } from "./tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { For, Show } from "solid-js";
import { render } from "solid-js/web";
import { editorIn } from "./tests/editorDriver";
import { Block, SurfaceContext } from "./render/BlockView";
import { ContextMenu } from "./actions/ContextMenu";
import { setGraphMeta } from "./graphSession";
import { doc } from "./document/model";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { editingId, endEdit, liveWriteTarget, loadRoutedPage, loadedPage, planningTarget, recordingTarget, resetStore, setRaw, startEditing, undo } from "./document";
import { evictIfNeeded, reloadPage } from "./document/workingSet";
import { ensurePageLoaded } from "./document";
import { blockPositionRef, resolveBlockRef } from "./document/edits/identity";
import { paneRouter } from "./navigation";
import { mainPaneRouter, resetTabsToJournals, resolveRouteBlock } from "./navigation/router";
import { PageView } from "./render/Page";
import { RightSidebar } from "./shell/RightSidebar";
import { acceptBlockRefPick, blockPickItems } from "./editor/blockRefPick";
import { resolveResultRow } from "./document";
import { clearSelection, cycleSelectionTasks, extendSelectionTo, indentSelection, moveSelection, moveSelectionItems, selectBlock, selectedIds } from "./actions/selection";
import { installKeybindings } from "./actions/keybindings";
import * as clipboard from "./actions/clipboard";
import { QueryMacro } from "./query/QueryMacro";
import { backendReadsQueries, blockRunResult } from "./tests/queryReadingsTestkit";
import { installFileDrop } from "./filedrop";
import { closeContextMenu, openBlockInSidebar, openContextMenu, openSheetCellContextMenu, rightSidebar, setRightSidebar, sidebarSurface } from "./ui";
import { tabTitle } from "./shell/TabBar";
import { beginPageHeaderEdit, deleteBlock, heldBlocks, setCollapsedTrees } from "./document";
import { pageToDto } from "./document/convert";
import type { BlockDto } from "./types";
import { corePage, outlineFile, type CorePage, type Tree } from "./document/coreKeys.test.support";
import { setToasts, toasts } from "./toasts";
import { t } from "./i18n";

const drag = vi.hoisted(() => ({ listener: null as null | ((event: unknown) => Promise<void>) }));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ onDragDropEvent: async (l: never) => { drag.listener = l; return () => {}; } }) }));
beforeAll(initParser);
let core: CorePage | undefined;
afterEach(() => { endEdit("blur"); vi.restoreAllMocks(); closeContextMenu(); resetTabsToJournals(); setRightSidebar([]); resetStore(); setToasts([]); document.body.replaceChildren(); core?.graph.free(); core = undefined; });

const shown = (ids: readonly string[] = loadedPage("P")!.roots, depth = 0): string[] =>
  ids.flatMap(id => [`${"  ".repeat(depth)}${doc.byId[id].raw}`, ...shown(doc.byId[id].children, depth + 1)]);
const key = (raw: string) => { const all = Object.values(doc.byId).filter(node => node.raw === raw); expect(all, raw).toHaveLength(1); return all[0].id; };
const told = () => toasts().map(toast => toast.message).includes(t("document-block-changed"));
const mount = (view: () => unknown) => render(view as never, document.body.appendChild(document.createElement("div")));
const open = async (text: string, files?: Record<string, string>) => { core = await corePage("pages/P.md", text, files); loadRoutedPage(core.read() as never); };
const outside = (text: string) => reloadPage(core!.outside(text) as never);
const click = (label: string) => {
  const item = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === label);
  expect(item, label).toBeDefined();
  item!.click();
};

const start = "- a\n- b\n- c\n\t- kid\n- d\n";
/** An outside change of `start`; `c`: where the block `c` is afterwards, null when it is gone or, `views`, has this text:
 * a view shows it, and a command that waited on `c` does nothing. */
const changes: Record<string, { text: string; c: number | null; under?: true; views?: string }> = {
  "a line is put above": { text: "- new\n- a\n- b\n- c\n\t- kid\n- d\n", c: 3 },
  "a line above goes": { text: "- b\n- c\n\t- kid\n- d\n", c: 1 },
  "it moves": { text: "- c\n\t- kid\n- a\n- b\n- d\n", c: 0 },
  "it moves under another": { text: "- a\n- b\n\t- c\n\t\t- kid\n- d\n", c: 2 },
  "lines around it are rewritten": { text: "- a2\n- b2\n- c\n\t- kid\n- d2\n", c: 2 },
  "blank bullets come": { text: "-\n- a\n-\n- b\n- c\n\t- kid\n- d\n", c: 4 },
  "another block takes its place": { text: "- a\n- b\n- d\n", c: null },
  "it is rewritten, with a line above": { text: "- new\n- a\n- b\n- c2\n\t- kid\n- d\n", c: null, views: "c2" },
  "a child comes": { text: "- a\n- b\n- c\n\t- kid\n\t- theirs\n- d\n", c: 2, under: true },
  "a neighbour goes under it": { text: "- a\n- b\n- c\n\t- kid\n\t- d\n", c: 2, under: true },
};

describe.each(Object.entries(changes))("%s", (_, { text, c, under, views = "c" }) => {
  const all = text.trimEnd().split("\n").map(line => line.replace(/\t/g, "  ").replace(/^( *)- ?/, "$1"));
  it("a zoomed view and a sidebar card show that block, or nothing and say so", async () => {
    await open(start);
    const route = { kind: "page", name: "P", pageKind: "page", block: key("c") } as never, card = { uuid: key("c"), page: "P", pageKind: "page" as const };
    outside(text);
    const now = Object.keys(doc.byId).find(id => doc.byId[id].raw === views) ?? null;
    expect(now === null).toBe(c === null && views === "c");
    expect(resolveRouteBlock(route)).toBe(now);
    expect(resolveBlockRef(card, { navigation: true })).toBe(now);
  });
  it.each(["block", "row"])("the Delete of a %s menu keeps its row and removes that block, or nothing and says so", async (menu) => {
    await open(start);
    const dispose = mount(() => <ContextMenu />);
    if (menu === "block") openContextMenu(1, 1, key("c")); else openSheetCellContextMenu(1, 1, key("kid"), { rowId: key("c") }, "main");
    const rows = () => [...document.querySelectorAll(".ctx-menu > *")].map(row => row.textContent), offered = rows();
    expect(offered.length).toBeGreaterThan(3);
    outside(text);
    expect(rows()).toEqual(offered);
    click(menu === "block" ? t("context-menu-ui-delete", { count: 1 }) : t("context-menu-ui-delete-row"));
    if (c === null || under) { expect(shown()).toEqual(all); expect(told()).toBe(true); }
    else { expect(shown()).toEqual(all.filter(line => !["c", "kid"].includes(line.trim()))); expect(told()).toBe(false); }
    dispose();
  });
  it("a late write lands in that block or nowhere", async () => {
    await open(start);
    const late = liveWriteTarget(key("c"), "block"), picker = planningTarget({ blockId: key("c"), which: "scheduled" })!, memo = recordingTarget(key("c"));
    outside(text);
    const now = c === null ? null : key("c");
    expect([late(), picker.resolve(), memo.key()]).toEqual([now, now, now]);
    expect(told()).toBe(now === null);
    expect(memo.append("spoken")).toBe(now !== null);
    expect(shown().filter(line => line.includes("spoken"))).toHaveLength(now === null ? 0 : 1);
    if (now) expect(doc.byId[now].raw).toBe("c\nspoken");
    memo.release(); planningTarget(null);
  });
  it("a file dropped on it is put at that block, or nowhere", async () => {
    await open(start);
    const dispose = mount(() => <SurfaceContext.Provider value="main"><Block id={key("c")} /></SurfaceContext.Provider>);
    const row = document.querySelector(`[data-block-id="${key("c")}"]`);
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => row });
    vi.spyOn(backend(), "importAsset").mockImplementation(async () => { outside(text); return "x.pdf"; });
    try {
      await installFileDrop();
      await drag.listener!({ payload: { type: "drop", paths: ["/tmp/x.pdf"], position: { x: 1, y: 1 } } });
      const lines = shown(), at = lines.findIndex(line => line.includes("x.pdf"));
      if (c === null) expect(lines).toEqual(all);
      else if (!lines[at].trim().startsWith("c")) { // else it is in the block itself
        const put = Object.values(doc.byId).find(node => node.raw.includes("x.pdf"))!, beside = put.parent ? doc.byId[put.parent].children : loadedPage("P")!.roots;
        expect(doc.byId[beside[beside.indexOf(put.id) - 1]].raw).toBe("c");
      }
    } finally { delete (document as Partial<Document>).elementFromPoint; dispose(); }
  });
});

const zoom = (block: string) => mainPaneRouter.replaceActiveRoute({ kind: "page", name: "P", pageKind: "page", block } as never);
const zoomed = () => resolveRouteBlock(mainPaneRouter.route());
const carded = () => rightSidebar().map(item => resolveBlockRef(item as never, { navigation: true }));

describe("a text rewritten in its place", () => {
  const follows = async (from: string, to: string, block = "b") => {
    await open(from);
    const id = Object.values(doc.byId).find(({ raw }) => raw.split("\n")[0] === block)!.id;
    zoom(id); openBlockInSidebar({ uuid: id, page: "P", pageKind: "page" });
    startEditing(id, 1);
    const late = liveWriteTarget(id, "block");
    outside(to);
    expect(late(), "a command waited for the text it was shown").toBe(null);
    const now = zoomed();
    expect([null, id]).toContain(now);
    expect(carded()).toEqual([now]);
    expect(editingId()).toBe(now);
    return now && doc.byId[now].raw;
  };
  it("keeps the caret, the zoomed view and the sidebar card", async () => expect(await follows("- a\n- b\n- c\n", "- a\n- b2\n- c\n")).toBe("b2"));
  it("again and again", async () => {
    await open("- a\n- b\n- c\n");
    zoom(key("b"));
    for (const raw of ["b2", "b3", "b", "b4"]) { outside(`- a\n- ${raw}\n- c\n`); expect(doc.byId[zoomed()!].raw).toBe(raw); }
  });
  it("keeps the tab's title, one sidebar card, and the card's end with its block", async () => {
    await open("- a\n- b\n- c\n");
    zoom(key("b")); openBlockInSidebar({ uuid: key("b"), page: "P", pageKind: "page" });
    outside("- a\n- b2\n- c\n");
    expect(tabTitle(mainPaneRouter.route())).toBe("b2");
    openBlockInSidebar({ uuid: key("b2"), page: "P", pageKind: "page" });
    expect(carded()).toEqual([key("b2")]);
    deleteBlock(key("b2"));
    expect(rightSidebar()).toEqual([]);
  });
  it("a change put back before the page is read again leaves the window with the core's keys", async () => {
    await open("- a\n- b\n- c\n");
    zoom(key("b"));
    core!.outside("- a\n- x\n- c\n");
    const back = { ...core!.outside("- a\n- b\n- c\n"), rev: "1" }; // the same bytes, so the same revision
    expect(back.blocks[1].id).toBe(key("b"));
    ensurePageLoaded(back as never);
    expect(key("b")).toBe(back.blocks[1].id);
    expect(zoomed()).toBe(key("b"));
  });
  // The old text still stands: the block may have moved there, or it or its twin went.
  it.each([["- x\n- x\n- z\n", "- new\n- z\n- x\n"], ["- x\n- x\n- z\n", "- new\n- x\n- z\n"]])("not when the old text still stands: %j, %j", async (from, to) => {
    await open(from);
    const id = loadedPage("P")!.roots[0];
    zoom(id); startEditing(id, 1);
    outside(to);
    expect([zoomed(), editingId()]).toEqual([null, null]);
    expect(told()).toBe(true);
  });
  it("with a line above", async () => expect(await follows("- a\n- b\n- c\n", "- new\n- a\n- b2\n- c\n")).toBe("b2"));
  it("with every line around it rewritten too", async () => expect(await follows("- a\n- b\n- c\n", "- a2\n- b2\n- c2\n")).toBe("b2"));
  it("not when the new text is a neighbour's", async () => expect(await follows("- a\n- t\n- t\n", "- t\n- t\n- t\n", "a")).toBeNull());
  it("not when a block known by its id stands there", async () => {
    const id = "\n  id:: 6a3b0c1e-1111-4111-8111-111111111111";
    expect(await follows(`- a\n- b\n- c${id}\n`, `- a\n- c2${id}\n- d\n`)).toBeNull();
  });
});

it("before the index is there, a change elsewhere on the page leaves the editor, the zoomed view, the card and a menu on their block", () => {
  // What a store without an index gives: the Rust test `the_window_test_shows_what_a_store_without_an_index_gives` holds the file.
  const { before, after } = JSON.parse(readFileSync("tests/fixtures/changed-before-the-index.json", "utf8"));
  const page = (dto: object) => ({ ...dto, id: "pages/P.md" }) as never;
  loadRoutedPage(page(before));
  const id = key("b");
  zoom(id); openBlockInSidebar({ uuid: id, page: "P", pageKind: "page" });
  startEditing(id, 1);
  const dispose = mount(() => <ContextMenu />);
  openContextMenu(1, 1, id);
  reloadPage(page(after));
  expect(shown()).toEqual(["top", "a", "b", "  c", "end"]);
  expect([editingId(), zoomed(), ...carded()]).toEqual([key("b"), key("b"), key("b")]);
  expect(told()).toBe(false);
  click(t("context-menu-ui-delete", { count: 1 }));
  expect(shown()).toEqual(["top", "a", "end"]);
  dispose();
});

describe("another program changes the text of a block known by its id::, on which a command waits", () => {
  const id = "6a3b0c1e-1111-4111-8111-111111111111";
  const text = (words: string, day: string, kid = "kid") => `- a\n- ${words}\n  SCHEDULED: <2026-10-${day} Wed>\n  id:: ${id}\n\t- ${kid}\n- c\n`;
  const block = () => loadedPage("P")!.roots[1];
  it.each([["the text", text("b from the phone", "14")], ["the day", text("b", "21")]])("%s: nothing is written over it and the user is told", async (_, to) => {
    await open(text("b", "14"));
    const row = { id: block(), page: "P", kind: "page" as const, dto: core!.read().blocks[1], ...readNow() };
    const late = [liveWriteTarget(block(), "block"), liveWriteTarget(row, "block"), planningTarget({ blockId: block(), which: "scheduled" })!.resolve];
    outside(to);
    expect(late.map(resolve => resolve())).toEqual([null, null, null]);
    expect(told()).toBe(true);
    planningTarget(null);
  });
  it.each([["its text", text("b from the phone", "14")], ["a block under it", text("b", "14", "kid\n\t  id:: 6a3b0c1e-1111-4111-8111-222222222222\n\t  more")]])("%s: Delete removes nothing", async (_, to) => {
    await open(text("b", "14", "kid\n\t  id:: 6a3b0c1e-1111-4111-8111-222222222222"));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(1, 1, block());
    outside(to);
    const before = shown();
    click(t("context-menu-ui-delete", { count: 1 }));
    expect(shown()).toEqual(before);
    expect(told()).toBe(true);
    dispose();
  });
  it("a change elsewhere, or the user's own typing, ends no command", async () => {
    await open(text("b", "14"));
    const late = liveWriteTarget(block(), "block");
    outside(`- new\n${text("b", "14")}`);
    expect(late()).toBe(loadedPage("P")!.roots[2]);
    const typed = liveWriteTarget(late()!, "block");
    setRaw(late()!, doc.byId[late()!].raw.replace("b", "b typed"));
    expect(typed()).toBe(loadedPage("P")!.roots[2]);
    expect(told()).toBe(false);
  });
});

it("Delete takes neither of two equal blocks when their parents change places", async () => {
  await open("- P\n\t- TODO review\n- Q\n\t- TODO review\n");
  const dispose = mount(() => <ContextMenu />);
  openContextMenu(1, 1, doc.byId[key("Q")].children[0]);
  outside("- Q\n\t- TODO review\n- P\n\t- TODO review\n");
  click(t("context-menu-ui-delete", { count: 1 }));
  expect(shown()).toEqual(["Q", "  TODO review", "P", "  TODO review"]);
  expect(told()).toBe(true);
  dispose();
});

describe("with the page and the sidebar on screen", () => {
  const rows = (root: ParentNode) => [...root.querySelectorAll<HTMLElement>(".ls-block[data-block-id]")].map(row => doc.byId[row.dataset.blockId!]?.raw);
  const page = () => document.querySelector<HTMLElement>("#seen-page")!, cards = () => document.querySelector<HTMLElement>(".right-sidebar-body")!;
  /** The page zoomed on `block`, which is a sidebar card too. */
  const seen = async (text: string, block: string, files?: Record<string, string>) => {
    await open(text, files);
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const read = vi.spyOn(backend(), "getPage").mockImplementation(async () => core!.read() as never);
    const id = Object.values(doc.byId).find(({ raw }) => raw.split("\n")[0] === block)!.id;
    zoom(id); openBlockInSidebar({ uuid: id, page: "P", pageKind: "page" });
    const dispose = mount(() => <><div id="seen-page"><PageView /></div><RightSidebar /></>);
    await vi.waitFor(() => { expect(rows(page())[0]).toBe(doc.byId[id].raw); expect(rows(cards())[0]).toBe(doc.byId[id].raw); });
    return { id, read, dispose };
  };
  const settle = async () => { for (let i = 0; i < 5; i++) await new Promise(done => setTimeout(done)); };

  it.each([["the zoomed page", "main", "b"], ["the zoomed page, on a child", "main", "kid"], ["the card", "card", "b"], ["the card, on a child", "card", "kid"]])(
    "another program rewrites the block under an open editor in %s: editor, caret, scroll position and card stay", async (_, where, edited) => {
      const { read, dispose } = await seen("- a\n- b\n\t- kid\n- c\n", "b");
      const surface = where === "main" ? "main" : sidebarSurface(rightSidebar()[0]), root = () => where === "main" ? page() : cards();
      startEditing(key(edited), 1, null, surface);
      await vi.waitFor(() => expect(editorIn(root()).value()).toBe(edited));
      const outline = page().querySelector(".ls-block")!.parentElement!, card = cards().firstElementChild!, reads = read.mock.calls.length, route = mainPaneRouter.route();
      page().scrollTop = 40;
      outside("- a\n- b2\n\t- kid\n- c\n");
      await settle();
      const now = edited === "b" ? "b2" : edited;
      expect([rows(page()), rows(cards())]).toEqual([["b2", "kid"], ["b2", "kid"]]);
      expect(editingId()).toBe(key(now));
      expect(editorIn(root()).value()).toBe(now);
      expect(editorIn(root()).selection()[0]).toBe(1);
      // The view was not loaded again, nor the card made anew.
      expect(read.mock.calls.length).toBe(reads);
      expect(mainPaneRouter.route()).toBe(route);
      expect(outline.isConnected && card.isConnected).toBe(true);
      expect(page().scrollTop).toBe(40);
      expect(tabTitle(mainPaneRouter.route())).toBe("b2");
      expect(told()).toBe(false);
      dispose();
    });

  it("an Undo on another page puts back a card and a view that show their block", async () => {
    const { id, dispose } = await seen("- a\n- b\n- c\n", "b");
    ensurePageLoaded({ id: "pages/Q.md", name: "Q", title: "Q", kind: "page", format: "md", pre_block: null, blocks: [{ id: "q", raw: "q", collapsed: false, children: [] }], rev: "1" } as never);
    setRaw("q", "typed");
    outside("- a\n- b2\n- c\n");
    undo();
    await settle();
    expect(doc.byId.q.raw).toBe("q");
    expect([zoomed(), carded()]).toEqual([id, [id]]);
    expect([rows(page()), rows(cards())]).toEqual([["b2"], ["b2"]]);
    dispose();
  });

  it.each([
    ["a text without a bullet that became a block", "intro [[Old]]\n\n- a\n- b [[Old]]\n", "- intro [[New]]\n- a\n- b [[New]]\n- theirs\n", null],
    ["a bullet that became page properties", "- alias:: x\n- a [[Old]]\n- b [[Old]]\n- c\n", "alias:: x\n\n- a [[New]]\n- b [[New]]\n- c\n- theirs\n", "b [[New]]"],
    ["a text without a bullet, no link in the block", "intro\n\n- a\n- b x\n", "- intro\n- a\n- b x\n- theirs\n", "b x"],
  ])("after a merge into a page beginning with %s, each view shows its block or none", async (_, from, to, now) => {
    const { dispose } = await seen(from, from.split("\n").find(line => line.startsWith("- b"))!.slice(2));
    outside(to);
    await settle();
    expect(zoomed() && doc.byId[zoomed()!].raw).toBe(now);
    expect(carded().map(id => id && doc.byId[id].raw)).toEqual([now]);
    expect(told()).toBe(now === null);
    dispose();
  });
});

describe("whoever acts later on a block another program rewrote does nothing, and says so", () => {
  const from = "- a\n- b\n- c\n", to = "- a\n- theirs\n- c\n";
  it("a menu on a selection: none of its commands", async () => {
    await open(from);
    const dispose = mount(() => <ContextMenu />);
    selectBlock(key("a")); extendSelectionTo(key("b"));
    openContextMenu(1, 1, key("a"));
    outside(to);
    document.querySelector<HTMLElement>(".ctx-headings .ctx-h:nth-child(2)")!.click();
    expect(shown()).toEqual(["a", "theirs", "c"]);
    expect(told()).toBe(true);
    clearSelection(); dispose();
  });
  it("a file drop", async () => {
    await open(from);
    const id = key("b");
    const dispose = mount(() => <SurfaceContext.Provider value="main"><Block id={id} /></SurfaceContext.Provider>);
    const row = document.querySelector(`[data-block-id="${id}"]`);
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => row });
    vi.spyOn(backend(), "importAsset").mockImplementation(async () => { outside(to); return "x.pdf"; });
    try {
      await installFileDrop();
      await drag.listener!({ payload: { type: "drop", paths: ["/tmp/x.pdf"], position: { x: 1, y: 1 } } });
      expect(shown()).toEqual(["a", "theirs", "c"]);
      expect(told()).toBe(true);
    } finally { delete (document as Partial<Document>).elementFromPoint; dispose(); }
  });
  it("a block picked in the list after `((`", async () => {
    await open(from);
    const [pick] = blockPickItems([{ page: "P", kind: "page", blocks: [core!.read().blocks[1]], ...readNow() } as never], "");
    outside(to);
    const insert = vi.fn();
    acceptBlockRefPick(pick.blockRef!, { intended: () => true, current: () => true, triggerOpen: () => true, sourcePage: () => "P", insert } as never);
    await vi.waitFor(() => expect(toasts()).toHaveLength(1));
    expect(insert).not.toHaveBeenCalled();
    expect(shown()).toEqual(["a", "theirs", "c"]);
  });
  it("a result row; the user's own typing changes nothing for it", async () => {
    await open(from);
    const row = () => answered(core!.read().blocks[1]);
    const shownRow = row();
    outside(to);
    expect(resolveResultRow(shownRow, "block")).toBeNull();
    outside(from);
    const typed = row();
    expect(resolveResultRow(typed, "block")?.id).toBe(key("b"));
    setRaw(key("b"), "typed");
    expect(resolveResultRow(typed, "block")?.raw).toBe("typed");
  });
  it.each([["", false], ["\n  id:: 6a3b0c1e-1111-4111-8111-111111111111", true]])("a recording, unless the block has an id::%s", async (id, lands) => {
    const text = (b: string) => `- a\n- ${b}${id}\n- c\n`;
    await open(text("b"));
    const block = loadedPage("P")!.roots[1], memo = recordingTarget(block);
    setRaw(block, doc.byId[block].raw.replace("b", "typed"));
    expect(memo.key()).toBe(block);
    outside(text("theirs"));
    reloadPage(core!.read() as never);
    expect(memo.append("spoken")).toBe(lands);
    expect(shown().join().includes("spoken")).toBe(lands);
    memo.release();
  });
});

it.each(["", "\n  id:: 6a3b0c1e-1111-4111-8111-111111111111"])("the text another program wrote into the open block%s is not overwritten by its old editor", async id => {
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  const text = (b: string) => `- a\n- ${b}\n  SCHEDULED: <2026-10-14 Wed>${id}\n- c\n`;
  await open(text("b"));
  const block = loadedPage("P")!.roots[1];
  startEditing(block, 0);
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <Show when={loadedPage("P")} keyed>{p => <For each={p.roots}>{id => <Block id={id} />}</For>}</Show>, root);
  const old = editorIn(root);
  outside(text("b from the phone"));
  old.reportBlur();
  await Promise.resolve();
  const now = loadedPage("P")!.roots[1];
  expect(doc.byId[now].raw.split("\n")[0]).toBe("b from the phone");
  expect(editingId()).toBe(now);
  expect(editorIn(root).value()).toContain("b from the phone");
  dispose();
});

it("Delete column removes the column its cell stands in, and says so when the cell is gone", async () => {
  const grid = (...rows: string[][]) => "- g\n  tine.view:: grid\n" + rows.map(([row, ...cells]) => `\t- ${row}\n` + cells.map(cell => `\t\t- ${cell}\n`).join("")).join("");
  const attempt = async (after: string) => {
    resetStore(); core?.graph.free();
    await open(grid(["r1", "a1", "b1"], ["r2", "a2", "b2"]));
    const dispose = mount(() => <ContextMenu />);
    openSheetCellContextMenu(1, 1, key("b1"), { rowId: key("r1"), column: true }, "main");
    outside(after);
    const before = shown();
    click(t("context-menu-ui-delete-column"));
    dispose();
    return before.filter(line => !shown().includes(line)).map(line => line.trim());
  };
  expect(await attempt(grid(["r1", "a1", "b1"], ["r2", "a2", "b2"], ["r3"]))).toEqual(["b1", "b2"]);
  // Another program put a column before it.
  expect(await attempt(grid(["r1", "n1", "a1", "b1"], ["r2", "n2", "a2", "b2"]))).toEqual(["b1", "b2"]);
  for (const after of [
    grid(["r1", "a1"], ["r2", "a2", "b2"]), // the cell went
    grid(["r1", "a1", "b1"], ["r2", "a2", "b2"], ["r3", "a3", "b3"]), // its column holds a new cell
  ]) { setToasts([]); expect(await attempt(after)).toEqual([]); expect(told()).toBe(true); }
});

it("an Undo step never reaches another block", async () => {
  await open(start);
  setRaw(key("c"), "typed");
  outside("- new\n- a\n- b\n- c\n\t- kid\n- d\n");
  const before = shown();
  undo();
  expect(shown()).toEqual(before);
});

it("an id:: names its block whatever its case", async () => {
  const low = "6a3b0c1e-1111-4111-8111-111111111111";
  await open(`- a\n- b\n  id:: ${low.toUpperCase()}\n`);
  for (const uuid of [low, low.toUpperCase()]) expect(doc.byId[resolveBlockRef({ uuid, page: "P", pageKind: "page" })!].raw).toMatch(/^b\n/);
});

it("a tab zoomed on a block of a page that left memory is saved by the block's place", async () => {
  await open(start);
  const router = paneRouter("main"), block = key("c"), ref: Parameters<typeof resolveBlockRef>[0] = { uuid: block, page: "P", pageKind: "page" };
  router.zoomToBlock({ name: "P", pageKind: "page", block } as never);
  router.openPageTarget({ name: "Elsewhere", pageKind: "page" } as never);
  for (let i = 0; i < 81; i++) ensurePageLoaded({ id: `pages/O${i}.md`, name: `O${i}`, title: `O${i}`, kind: "page", pre_block: null, blocks: [], rev: "1" } as never);
  evictIfNeeded();
  expect(loadedPage("P")).toBeUndefined();
  expect(blockPositionRef(ref).blockPos).toEqual([2]);
  // Loaded again in the same session, its key names it still.
  outside("- new\n- a\n- b\n- c\n\t- kid\n- d\n");
  expect(doc.byId[resolveBlockRef(blockPositionRef(ref), { navigation: true })!].raw).toBe("c");
  // Gone when the page leaves memory again: no place is saved, where another block would stand.
  outside("- a\n- b\n- d\n");
  for (let i = 0; i < 81; i++) ensurePageLoaded({ id: `pages/R${i}.md`, name: `R${i}`, title: `R${i}`, kind: "page", pre_block: null, blocks: [], rev: "1" } as never);
  evictIfNeeded();
  expect(loadedPage("P")).toBeUndefined();
  expect(blockPositionRef(ref).blockPos).toBeUndefined();
});

it("a zoomed view whose block another program removed shows the page and says so, once", async () => {
  await open(start);
  vi.spyOn(backend(), "getPage").mockImplementation(async () => core!.read() as never);
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "P", pageKind: "page", block: key("c") } as never);
  const dispose = mount(() => <PageView />);
  const seen = () => [...document.querySelectorAll<HTMLElement>(".ls-block[data-block-id]")].map(row => doc.byId[row.dataset.blockId!]?.raw);
  try {
    await vi.waitFor(() => expect(seen()).toEqual(["c", "kid"]));
    outside("- new\n- c\n\t- kid\n- a\n");
    await vi.waitFor(() => expect(seen()).toEqual(["c", "kid"]));
    expect(told()).toBe(false);
    outside("- new\n- a\n");
    await vi.waitFor(() => expect(seen()).toEqual(["new", "a"]));
    expect(told()).toBe(true);
    setToasts([]);
    outside("- new\n- a\n- later\n");
    await vi.waitFor(() => expect(seen()).toEqual(["new", "a", "later"]));
    expect(told()).toBe(false);
  } finally { dispose(); resetTabsToJournals(); }
});

it("the fold of a query shown from a page that is not loaded stays with its block, and no other query gets it", async () => {
  setGraphMeta({ root: "/g", key: "/g", session_id: "g" } as never);
  const query = "- {{query (task TODO)}}\n";
  backendReadsQueries({ "(task TODO)": { form: "(task TODO)" } });
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) } as never);
  const folded = async (block: string, press = false) => {
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <QueryMacro body="query (task TODO)" blockId={block} currentPage="P" />, root);
    const button = () => root.querySelector<HTMLElement>(".query-collapse");
    await vi.waitFor(() => expect(button()).not.toBeNull());
    if (press) button()!.click();
    const state = button()!.title;
    dispose(); root.remove();
    return state;
  };
  core = await corePage("pages/P.md", `${query}- between\n${query}- end\n`);
  const keys = () => core!.read().blocks.filter(block => block.raw.startsWith("{{")).map(block => block.id);
  const [one, two] = keys(), plain = await folded(one), pressed = await folded(two, true);
  expect(pressed).not.toBe(plain);
  core.outside(`- above\n${query}- between\n${query}- end\n`);
  expect(await Promise.all(keys().map(id => folded(id)))).toEqual([plain, pressed]);
  // One of the two goes: the other stands between the same lines as before.
  core.outside(`- above\n- between\n${query}- end\n`);
  expect(await Promise.all(keys().map(id => folded(id)))).toEqual([pressed]);
  // An equal one comes beside it, and which is which is not known: neither has a fold.
  core.outside(`- above\n- between\n${query}${query}- end\n`);
  expect(await Promise.all(keys().map(id => folded(id)))).toEqual([plain, plain]);
  setGraphMeta(null);
  localStorage.clear();
});

/** `dto` as a row of an answer read now. */
const answered = (dto: BlockDto) => ({ id: dto.id, page: "P", kind: "page" as const, dto, ...readNow() });
/** Tine saves the page as it is shown; then another device adds a line at its end. */
const synced = () => {
  const tree = ({ raw, children }: BlockDto): Tree => [raw, children.map(tree)], page = { ...core!.read(), blocks: pageToDto("P")!.blocks };
  core!.save(page);
  outside(`${outlineFile(page.blocks.map(tree))}- synced\n`);
};

describe("a text that stands twice names no block for whoever waited", () => {
  // Another program swaps two equal parents: by key and text the first still stands where the second does now.
  const swaps: [string, string, string][] = [
    ["whose children are repeated too", "- P\n\t- a\n- P\n\t- b\n- a\n- b\n", "- P\n\t- b\n- P\n\t- a\n- a\n- b\n"],
    ["across a line that stays", "- P\n\t- a\n- Divider\n- P\n\t- b\n", "- P\n\t- b\n- Divider\n- P\n\t- a\n"],
  ];
  it.each(swaps)("two equal parents %s: recording, late write, menu, Delete and row do nothing", async (_, from, to) => {
    await open(from);
    const block = loadedPage("P")!.roots[0], dto = core!.read().blocks[0];
    const row = answered(dto), memo = recordingTarget(block), late = liveWriteTarget(block, "block"), lateRow = liveWriteTarget(row, "block");
    expect(resolveResultRow(row, "block")?.id).toBe(block);
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(1, 1, block);
    outside(to);
    const after = shown();
    expect(memo.append("spoken")).toBe(false);
    expect([late(), lateRow(), resolveResultRow(row, "block")]).toEqual([null, null, null]);
    document.querySelector<HTMLElement>(".ctx-headings .ctx-h:nth-child(2)")!.click();
    expect(shown()).toEqual(after);
    expect(told()).toBe(true);
    memo.release(); dispose();
  });
  it.each(swaps)("two equal parents %s: Delete removes neither", async (_, from, to) => {
    await open(from);
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(1, 1, loadedPage("P")!.roots[0]);
    outside(to);
    const after = shown();
    click(t("context-menu-ui-delete", { count: 1 }));
    expect(shown()).toEqual(after);
    expect(told()).toBe(true);
    dispose();
  });
  it("an equal block came, then the first went: a menu, a late write and a recording reach neither", async () => {
    await open("- a\n- b\n- c\n");
    const block = key("b"), late = liveWriteTarget(block, "block"), memo = recordingTarget(block), dispose = mount(() => <ContextMenu />);
    openContextMenu(1, 1, block);
    outside("- a\n- b\n- c\n- b\n");
    outside("- a\n- c\n- b\n");
    const after = shown();
    click(t("context-menu-ui-delete", { count: 1 }));
    expect([late(), memo.append("spoken"), shown()]).toEqual([null, false, after]);
    memo.release(); dispose();
  });
  it("the row acts again once its answer is read again", async () => {
    await open(swaps[0][1]);
    outside(swaps[0][2]);
    const block = core!.read().blocks[0];
    expect(resolveResultRow(answered(block), "block")?.id).toBe(block.id);
  });
});

describe("a selection is a command that waits", () => {
  const press = (key: string, ctrlKey = false) => window.dispatchEvent(new KeyboardEvent("keydown", { key, ctrlKey, bubbles: true, cancelable: true }));
  const keys = [["Delete", () => press("Delete")], ["Backspace", () => press("Backspace")], ["Cut", () => press("x", true)]] as const;
  const from = "- a\n- b\n\t- kid\n- c\n";
  const chosen = async (text: string, block: string) => {
    await open(text);
    vi.spyOn(clipboard, "copyBlockOutline").mockImplementation((async () => {}) as never);
    selectBlock(block === "" ? Object.values(doc.byId).find(node => !node.raw)!.id : key(block));
    stop = installKeybindings();
  };
  let stop = () => {};
  afterEach(() => { stop(); clearSelection(); });
  const settled = () => new Promise(done => setTimeout(done));
  describe.each(keys)("%s", (_, remove) => {
    it.each([
      ["the block was rewritten", "- a\n- theirs\n\t- kid\n- c\n"],
      ["a block below it was rewritten", "- a\n- b\n\t- theirs\n- c\n"],
      ["a block came below it", "- a\n- b\n\t- kid\n\t- theirs\n- c\n"],
    ])("%s elsewhere: the text stays, the user is told, the selection ends", async (_, to) => {
      await chosen(from, "b");
      outside(to);
      const after = shown();
      remove(); await settled();
      expect(shown()).toEqual(after);
      expect(told()).toBe(true);
      expect(selectedIds()).toEqual([]);
      expect(clipboard.copyBlockOutline, "a refused Cut leaves the clipboard").not.toHaveBeenCalled();
    });
    it.each([["b", from], ["", "- a\n-\n- c\n"]])("another device adds a line elsewhere: %j goes", async (block, text) => {
      await chosen(text, block);
      outside(`${text}- synced\n`);
      remove(); await settled();
      expect(shown()).toEqual(["a", "c", "synced"]);
      expect(told()).toBe(false);
    });
  });
  it("of several blocks, one rewritten: none goes; extending does not renew what was chosen before", async () => {
    await chosen("- a\n- b\n- c\n", "a");
    outside("- theirs\n- b\n- c\n");
    moveSelection(1, true);
    expect(selectedIds()).toHaveLength(2);
    press("Delete");
    expect(shown()).toEqual(["theirs", "b", "c"]);
    expect(told()).toBe(true);
  });
  it.each<[string, () => unknown, string[]]>([
    ["ticked and undone", () => { cycleSelectionTasks(); undo(); }, ["a", "c", "synced"]],
    ["ticked", () => cycleSelectionTasks(), ["a", "c", "synced"]],
    ["moved", () => moveSelectionItems(-1), ["a", "c", "synced"]],
    ["indented", () => indentSelection(), ["a", "c", "synced"]],
    ["folded", () => setCollapsedTrees([key("b")], true), ["a", "c", "synced"]],
  ])("what the user did to it is no difference: %s", async (_, act, left) => {
    await chosen(from, "b");
    await act(); await settled();
    synced();
    press("Delete");
    expect(shown()).toEqual(left);
    expect(told()).toBe(false);
  });
});

describe("another device adds a line elsewhere: whoever waited on the one block with its text goes on", () => {
  it.each([["below", "-\n- synced\n"], ["above", "- synced\n-\n"]])("a recording in the only empty bullet, a line %s", async (_, to) => {
    await open("-\n");
    const memo = recordingTarget(loadedPage("P")!.roots[0]);
    outside(to);
    expect(memo.append("spoken")).toBe(true);
    expect(shown().sort()).toEqual(["spoken", "synced"]);
    memo.release();
  });
  it("a recording, after the user typed and saved in that bullet", async () => {
    await open("-\n");
    const block = loadedPage("P")!.roots[0], memo = recordingTarget(block);
    setRaw(block, "minutes");
    synced();
    expect(memo.append("spoken")).toBe(true);
    expect(shown()).toEqual(["minutes\nspoken", "synced"]);
    memo.release();
  });
  it("a recording in a block another program moved", async () => {
    await open("- a\n- b\n- c\n");
    const memo = recordingTarget(key("b"));
    setRaw(key("b"), "typed");
    core!.save({ ...core!.read(), blocks: pageToDto("P")!.blocks });
    outside("- a\n\t- typed\n- c\n");
    expect(memo.append("spoken")).toBe(true);
    memo.release();
  });
  it.each(["a", "", "x\n  id:: 6a3b0c1e-1111-4111-8111-111111111111"])("a menu command, a late write and a row on %j", async raw => {
    await open(`- a\n-\n- x\n  id:: 6a3b0c1e-1111-4111-8111-111111111111\n- t\n- t\n`);
    const at = Object.values(doc.byId).find(node => node.raw === raw.replace("\n  ", "\n"))!.id;
    const late = liveWriteTarget(at, "block"), row = answered(core!.read().blocks.find(({ id }) => id === at)!);
    outside(`- synced\n- a\n-\n- x\n  id:: 6a3b0c1e-1111-4111-8111-111111111111\n- t\n- t\n`);
    expect([late(), resolveResultRow(row, "block")?.id]).toEqual([at, at]);
    expect(told()).toBe(false);
  });
  it("a row after the user's second edit, before its answer is read again", async () => {
    await open("- a\n- b\n- c\n");
    const save = () => core!.save({ ...core!.read(), blocks: pageToDto("P")!.blocks }).blocks[1];
    setRaw(key("b"), "b2");
    const between = answered(save());
    setRaw(key("b2"), "b3");
    expect(resolveResultRow(between, "block")?.raw).toBe("b3");
    save();
    setRaw(key("b3"), "b4");
    expect(resolveResultRow(between, "block")?.raw).toBe("b4");
    expect(resolveResultRow({ ...between, dto: { ...between.dto, raw: "never" } }, "block")).toBeNull();
  });
});

it("a page with an unfinished header opens again at the same revision, its draft intact", async () => {
  await open("alias:: x\n\n- a\n");
  const header = beginPageHeaderEdit("P")!;
  setRaw(header, "alias:: x\nunfinished");
  expect(pageToDto("P")).toBeNull();
  expect(ensurePageLoaded(core!.read() as never)).toBeNull();
  expect(shown()).toEqual(["alias:: x\nunfinished", "a"]);
});

/** A page whose blocks know who they are, which no text says, and a program that changes it. */
type Who = { who: number; raw: string; children: Who[] };
class Program {
  private seed = 0x2545f491;
  private fresh = 0;
  roll(n: number): number { this.seed ^= this.seed << 13; this.seed ^= this.seed >>> 17; this.seed ^= this.seed << 5; return (this.seed >>> 0) % n; }
  raw(): string {
    const id = `6a3b0c1e-1111-4111-8111-11111111111${this.roll(3)}`;
    return ["", "P", "P", "a", "b", `w${++this.fresh}`, `w${++this.fresh}`, `i${++this.fresh}\nid:: ${id}`][this.roll(8)];
  }
  block(children: Who[] = []): Who { return { who: ++this.fresh, raw: this.raw(), children }; }
  page(): Who[] {
    const roots: Who[] = [];
    for (let i = 0; i <= 2 + this.roll(5); i++) { const all = lists(roots); all[this.roll(all.length)].push(this.block()); }
    return roots;
  }
  /** One insertion, deletion, move, copy, swap or rewrite, of a block with all below it, wherever it stands. */
  change(roots: Who[]): void {
    const spots = () => lists(roots).flatMap(list => list.map((block, at) => ({ list, at, block })));
    const pick = () => { const all = spots(); return all[this.roll(all.length)]; };
    const put = (block: Who) => { const all = lists(roots), list = all[this.roll(all.length)]; list.splice(this.roll(list.length + 1), 0, block); };
    const one = pick(), what = this.roll(7);
    if (what === 0) put(this.block());
    else if (what === 1 && spots().length > flat([one.block]).length) one.list.splice(one.at, 1);
    else if (what === 2) { one.list.splice(one.at, 1); put(one.block); }
    else if (what === 3) { const copy = (block: Who): Who => ({ ...block, who: ++this.fresh, children: block.children.map(copy) }); put(copy(one.block)); }
    else if (what < 6) {
      const others = spots().filter(({ block }) => block.raw === one.block.raw || this.roll(4) === 0);
      const other = others[this.roll(others.length)];
      if (!other || flat([one.block]).includes(other.block) || flat([other.block]).includes(one.block)) return;
      one.list[one.at] = other.block; other.list[other.at] = one.block;
    } else one.block.raw = this.raw();
  }
}
const flat = (blocks: readonly Who[]): Who[] => blocks.flatMap(block => [block, ...flat(block.children)]);
const lists = (roots: Who[]): Who[][] => [roots, ...flat(roots).map(block => block.children)];
/** What a text calls its block. */
const name = (raw: string): string => raw.split("id:: ")[1] ?? raw;
const reads = (block: Who): string => JSON.stringify([block.raw, block.children.map(reads)]);

it("whatever another program does, no command that waited reaches a block that is not the one shown", async () => {
  const program = new Program(), file = (roots: Who[]) => { const tree = ({ raw, children }: Who): Tree => [raw, children.map(tree)]; return outlineFile(roots.map(tree)); };
  const keys = (ids: readonly string[] = loadedPage("P")!.roots): string[] => ids.flatMap(id => [id, ...keys(doc.byId[id].children)]);
  let page = program.page(), accepted = 0, refused = 0;
  await open(file(page));
  for (let round = 0; round < 1500; round++) {
    if (round % 10 === 0) outside(file(page = program.page()));
    const now = keys(), rows = new Map<string, BlockDto>(), index = (blocks: BlockDto[]) => blocks.forEach(block => { rows.set(block.id, block); index(block.children); });
    index(core!.read().blocks);
    const waiting = flat(page).map((block, at) => ({ block, key: now[at], late: liveWriteTarget(now[at], "block"), may: heldBlocks(), row: answered(rows.get(now[at])!), memo: recordingTarget(now[at]) }));
    if (program.roll(3) === 0) { // The user types in a block, and it is saved.
      const at = program.roll(now.length), typed = flat(page)[at];
      if (!typed.raw.includes("id::")) {
        setRaw(now[at], typed.raw = program.raw().split("\n")[0]);
        core!.save({ ...core!.read(), blocks: pageToDto("P")!.blocks });
      }
    }
    // One or two texts come in, each with one to three changes.
    const shownThen = waiting.map(({ block }) => ({ who: block.who, raw: block.raw, reads: reads(block) })), anew = new Set<string>(), unsure = new Set<number>();
    for (let text = 0; text <= program.roll(2); text++) {
      const was = new Map(flat(page).map(({ who, raw }) => [who, raw]));
      page = structuredClone(page);
      for (let change = 0; change <= program.roll(3); change++) program.change(page);
      const is = new Map(flat(page).map(({ who, raw }) => [who, raw]));
      // The one thing nobody can tell: a text went, and the same text was made anew elsewhere.
      const only = (one: Map<number, string>, other: Map<number, string>) => [...one].filter(([who, raw]) => other.get(who) !== raw).map(([, raw]) => raw);
      const made = only(is, was), once = (texts: Map<number, string>, raw: string) => [...texts.values()].filter(other => name(other) === name(raw)).length === 1;
      for (const raw of only(was, is)) if (made.some(other => name(other) === name(raw))) anew.add(name(raw));
      for (const [who, raw] of was) if (is.get(who) !== raw || !once(was, raw) || !once(is, raw)) unsure.add(who);
      outside(file(page));
      expect(shown()).toHaveLength(is.size);
    }
    const after = keys(), blocks = flat(page);
    waiting.forEach(({ key, late, may, row, memo }, at) => {
      const then = shownThen[at], reached = blocks[after.indexOf(key)], where = `${JSON.stringify(shownThen)}\n${file(page)}\n${then.raw}`;
      const targets = [late(), resolveResultRow(row, "block")?.id ?? null, then.raw.includes("id::") ? null : memo.key()].filter(id => id !== null);
      memo.release();
      if (targets.length) {
        expect(reached.raw, where).toBe(then.raw);
        if (reached.who !== then.who && reads(reached) !== then.reads) { expect([...anew], where).toContain(name(then.raw)); }
        accepted++;
      } else refused++;
      if (may([key], "tree")) expect(reads(reached), where).toBe(then.reads);
      // A block that stayed, and whose text (blank ones have no name) stood once all the time, is never refused.
      if (then.raw && !unsure.has(then.who)) expect(targets.length, where).toBeGreaterThan(0);
    });
    setToasts([]);
  }
  expect(accepted).toBeGreaterThan(1000);
  expect(refused).toBeGreaterThan(1000);
});

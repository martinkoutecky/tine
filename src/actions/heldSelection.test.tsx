import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { createEffect, createRoot, createSignal, For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { applyGraphChange, captureToPage, ensurePageLoaded, loadFeed, node, loadedPage, resetStore, undo } from "../document";
import { LiveRefGroup } from "../references/view/LiveRefGroup";
import { backend } from "../interface/backend";
import { ContextMenu } from "./ContextMenu";
import { cellSel, selectCells } from "./index";
import { Block } from "../render";
import { setGraphMeta } from "../graphSession";
import { closeContextMenu, closeDatePicker, contextMenu, datePicker, openContextMenu } from "../ui";
import { DatePicker } from "../components/DatePicker";
import { setToasts, toasts } from "../toasts";
import type { BlockDto } from "../types";
import { editorIn, maybeEditorIn } from "../tests/editorDriver";
import { recordOutline } from "../document/instance";
import { reloadPage } from "../document/workingSet";
import { registerWindow } from "../windowRealm";
import { clearSelection, cycleSelectionTasks, deleteSelection, expandBlockSelection, extendSelectionTo, moveSelection, selectBlock, selectedIds, topSelected } from "./selection";
import { installKeybindings } from "./keybindings";

beforeAll(initParser);
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.(); dispose = undefined;
  closeContextMenu(); closeDatePicker(); clearSelection(); resetStore(); setToasts([]); vi.restoreAllMocks();
  document.body.replaceChildren();
});
function mount(view: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(view, root);
  return root;
}
const page = (...texts: string[]) => ({
  id: "pages/P.md", name: "P", title: "P", kind: "page" as const, pre_block: null, stamp: texts.join(","),
  blocks: texts.map((raw, index) => ({ id: String(index), raw, collapsed: false, children: [] })),
});

it("an insertion above a selection moves it once, and Undo restores only the task", () => {
  ensurePageLoaded(page("alpha", "beta"));
  selectBlock("1");
  const seen: string[][] = [];
  const dispose = createRoot(stop => { createEffect(() => { seen.push(selectedIds()); }); return stop; });
  try {
    reloadPage(page("first", "alpha", "beta"));
    expect(seen).toEqual([["1"], ["2"]]);
    cycleSelectionTasks();
    expect(node("2").raw).toMatch(/beta/);
    expect(node("2").raw).not.toBe("beta");
    expect(node("1").raw).toBe("alpha");
    expect(undo()).toBe(true);
    expect(node("2").raw).toBe("beta");
    expect(node("0").raw).toBe("first");
  } finally { dispose(); }
});

it("a preamble edit keeps twins under the same known outline", () => {
  ensurePageLoaded(page("beta", "beta"));
  selectBlock("1");
  reloadPage({ ...page("beta", "beta"), pre_block: "tags:: team" });
  expect(selectedIds()).toEqual(["1"]);
  reloadPage(page("beta", "beta", "more"));
  expect(selectedIds()).toEqual([]);
});

it("a selection whose outline was dropped stays through another page's change and never lands on another block", async () => {
  ensurePageLoaded(page("beta", "beta"));
  selectBlock("1");
  for (let i = 0; i <= 4096; i++) recordOutline("P", `save${i}`, true);
  await applyGraphChange({ name: "Q", kind: "page", created: false, removed: false,
    answers: { rev: "1", writerSession: null, blockRefCounts: {}, summary: { rev: "1", full: false, pages: ["q"], blocks: [], linksTo: [], props: {}, inventoryChanged: false } } } as never);
  expect(selectedIds()).toEqual(["1"]);
  reloadPage(page("first", "beta", "beta"));
  expect(selectedIds()).toEqual([]);
  deleteSelection();
  expect(["0", "1", "2"].map(id => node(id).raw)).toEqual(["first", "beta", "beta"]);
  expect(undo()).toBe(false);
});

it.each(["inserted", "beta"])("a range cannot absorb %s", extra => {
  ensurePageLoaded(page("alpha", "beta", "gamma"));
  selectBlock("1"); extendSelectionTo("2");
  reloadPage(page("alpha", "beta", extra, "gamma"));
  expect(selectedIds()).toEqual([]);
  cycleSelectionTasks();
  expect(node("2").raw).toBe(extra);
  expect(undo()).toBe(false);
});

it("Delete in a second window leaves the selected block intact", () => {
  const iframe = document.createElement("iframe");
  document.body.append(iframe);
  const win = iframe.contentWindow! as Window & typeof globalThis;
  const close = registerWindow("second", win), off = installKeybindings();
  try {
    ensurePageLoaded(page("alpha", "beta"));
    selectBlock("1");
    win.dispatchEvent(new win.Event("focus"));
    win.document.body.dispatchEvent(new win.KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    expect(node("1")?.raw).toBe("beta");
  } finally { off(); close(); iframe.remove(); }
});

const day = (at: number, ...texts: string[]) => ({
  id: `journals/2026_12_${at}.md`, name: `Dec ${at}`, title: `Dec ${at}`, kind: "journal" as const, day: 20261200 + at,
  pre_block: null, stamp: texts.join(","), rev: texts.join(","),
  blocks: texts.map((raw, index) => ({ id: `d${at}-${index}`, raw, collapsed: false, children: [] })),
});
const days = () => [22, 20, 18].flatMap(at => loadedPage(`Dec ${at}`)?.roots.map(id => node(id).raw) ?? []);

it.each([
  ["the feed refreshes", undefined],
  ["the day rolls over", { preserveExisting: true, mergeByDay: true }],
] as const)("a journal day that arrives inside a range when %s keeps its blocks", (_when, options) => {
  loadFeed([day(22, "today"), day(18, "older")]);
  selectBlock("d22-0"); extendSelectionTo("d18-0");
  expect(topSelected()).toEqual(["d22-0", "d18-0"]);
  loadFeed([day(22, "today"), day(20, "synced", "too"), day(18, "older")], options);
  deleteSelection();
  expect(days()).toEqual(["today", "synced", "too", "older"]);
  expect(undo()).toBe(false);
  extendSelectionTo("d18-0");
  expect(topSelected()).toHaveLength(4);
});

it("a feed refresh that brings nothing between the chosen days keeps the range", () => {
  loadFeed([day(22, "today"), day(20, "middle")]);
  selectBlock("d22-0"); extendSelectionTo("d20-0");
  loadFeed([day(22, "today"), day(20, "middle"), day(18, "older")]);
  expect(topSelected()).toEqual(["d22-0", "d20-0"]);
});

it("a capture appended to today does not join a range that ends there", async () => {
  loadFeed([day(22, "first", "last"), day(20, "older")]);
  selectBlock("d22-0"); extendSelectionTo("d20-0");
  vi.spyOn(backend(), "getPage").mockResolvedValue(day(22, "first", "last"));
  await captureToPage("Dec 22", "captured");
  expect(days()).toEqual(["first", "last", "captured", "older"]);
  deleteSelection();
  expect(days()).toEqual(["first", "last", "captured", "older"]);
});

it("a row that a refresh puts between two chosen result rows is not deleted", () => {
  ensurePageLoaded(page("one", "three"));
  ensurePageLoaded({ ...page("two"), id: "pages/Q.md", name: "Q", title: "Q", blocks: [{ id: "q", raw: "two", collapsed: false, children: [] }] });
  const [roots, setRoots] = createSignal(["0", "1"]);
  const scope = { get roots() { return roots(); }, navOnly: true };
  selectBlock("0", scope); extendSelectionTo("1", scope);
  setRoots([]);
  expect(selectedIds()).toEqual([]);
  setRoots(["0", "1"]);
  expect(selectedIds()).toEqual(["0", "1"]);
  setRoots(["1", "0"]);
  expect(selectedIds()).toEqual([]);
  setRoots(["0", "1"]);
  expect(selectedIds()).toEqual([]);

  selectBlock("0", scope); extendSelectionTo("1", scope);
  setRoots(["0", "q", "1"]);
  deleteSelection();
  expect(["0", "1", "q"].map(id => node(id)?.raw)).toEqual(["one", "three", "two"]);
});

it("Select All over an outline moves with its rows and drops no newcomer in", () => {
  ensurePageLoaded(page("alpha", "beta"));
  expandBlockSelection({ scope: { roots: ["0", "1"] }, surface: "main" });
  reloadPage(page("first", "alpha", "beta"));
  expect(topSelected()).toEqual(["1", "2"]);
  deleteSelection();
  expect(loadedPage("P")!.roots.map(id => node(id).raw)).toEqual(["first"]);
});

const uuid = "ab000000-0000-4000-8000-000000000022";
it.each([["ref", false], ["ref", true], ["query", false], ["query", true], ["embed", true]] as const)(
  "a selected %s row (id:: %s) stays selected when another block of its page changes outside", async (surface, authored) => {
    const chosen = authored ? `beta\nid:: ${uuid}` : "beta";
    const source = (...above: string[]) => {
      const dto = page(...above, chosen);
      if (authored) dto.blocks.at(-1)!.id = uuid;
      return dto;
    };
    const first = source("alpha");
    const row = (dto: ReturnType<typeof page>) => ({ stamp: dto.stamp, blocks: [{ ...dto.blocks.at(-1)!, has_id: authored } as BlockDto] });
    const [shown, setShown] = createSignal(row(first));
    ensurePageLoaded(first);
    vi.spyOn(backend(), "getPage").mockResolvedValue(first);
    const root = mount(() => <LiveRefGroup page="P" kind="page" path={first.id} surface={surface} eager
      embedId={surface === "embed" ? uuid : undefined} stamp={shown().stamp} blocks={shown().blocks} />);
    const live = () => root.querySelector<HTMLElement>(".ls-block:not(.ref-block)[data-block-id]");
    await vi.waitFor(() => expect(live()).toBeTruthy());
    live()!.querySelector(".block-content")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
    await vi.waitFor(() => expect(maybeEditorIn(root)).toBeTruthy());
    editorIn(root).keydown({ key: "Escape", bubbles: true, cancelable: true });
    expect(topSelected().map(id => node(id).raw)).toEqual([chosen]);
    const changed = source("changed", "more");
    reloadPage(changed);
    setShown(row(changed));
    await vi.waitFor(() => expect(live()?.dataset.blockId).toBe(changed.blocks.at(-1)!.id));
    expect(topSelected().map(id => node(id).raw)).toEqual([chosen]);
    deleteSelection();
    expect(loadedPage("P")!.roots.map(id => node(id).raw)).toEqual(["changed", "more"]);
  });

it.each(["Delete block", "H2", "yellow"])("%s in a menu opened before a line arrived above changes nothing and says why", name => {
  ensurePageLoaded(page("alpha", "beta"));
  mount(() => <ContextMenu />);
  openContextMenu(1, 1, "1");
  const entry = () => [...document.querySelectorAll<HTMLElement>(".ctx-item, .ctx-h, .ctx-color")]
    .find(el => el.textContent?.trim() === name || el.title === name)!;
  expect(entry(), name).toBeTruthy();
  reloadPage(page("first", "alpha", "beta"));
  entry().click();
  expect(loadedPage("P")!.roots.map(id => node(id).raw)).toEqual(["first", "alpha", "beta"]);
  expect(toasts().map(toast => toast.message)).toEqual([expect.stringContaining("This block changed elsewhere")]);
  expect(undo()).toBe(false);

  openContextMenu(1, 1, "2");
  entry().click();
  expect(node("1").raw).toBe("alpha");
  expect(node("2")?.raw).not.toBe("beta");
});

it("a menu on a multi-selection acts on the chosen blocks under their new keys", () => {
  ensurePageLoaded(page("alpha", "beta", "gamma"));
  mount(() => <ContextMenu />);
  selectBlock("1"); extendSelectionTo("2");
  openContextMenu(1, 1, "2");
  reloadPage(page("first", "alpha", "beta", "gamma"));
  [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(el => el.textContent?.trim() === "Delete blocks")!.click();
  expect(loadedPage("P")!.roots.map(id => node(id).raw)).toEqual(["first", "alpha"]);
});

it.each([
  ["Numbered list", ["first", "alpha", "beta\nlogseq.order-list-type:: number", "gamma\nlogseq.order-list-type:: number"]],
  ["Cut blocks", ["first", "alpha"]],
])("%s in a menu opened before a line arrived above acts on the chosen blocks", async (name, after) => {
  const cut = vi.spyOn(await import("./cut"), "cutBlocks").mockImplementation(async (ids, _text, _again, remove) => { cutIds = [...ids].map(id => node(id).raw); remove(); });
  let cutIds: string[] = [];
  ensurePageLoaded(page("alpha", "beta", "gamma"));
  mount(() => <ContextMenu />);
  selectBlock("1"); extendSelectionTo("2");
  openContextMenu(1, 1, "2");
  reloadPage(page("first", "alpha", "beta", "gamma"));
  const row = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(el => el.textContent?.trim() === name);
  expect(row, name).toBeTruthy();
  row!.click();
  expect(loadedPage("P")!.roots.map(id => node(id).raw)).toEqual(after);
  if (cut.mock.calls.length) expect(cutIds).toEqual(["beta", "gamma"]);
});

const texts = () => loadedPage("P")!.roots.map(id => node(id).raw);
const entryIn = (root: HTMLElement, name: string) => [...document.querySelectorAll<HTMLElement>(".ctx-item, .ctx-h")]
  .find(el => el.textContent?.trim() === name || el.title === name);
const key = (init: KeyboardEventInit) =>
  document.body.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));

it.each([
  ["Down", { key: "ArrowDown" }], ["Shift+Down", { key: "ArrowDown", shiftKey: true }], ["Up", { key: "ArrowUp" }],
])("%s while a menu on two chosen blocks is open leaves the blocks chosen; a new choice closes the menu", (_name, init) => {
  const off = installKeybindings();
  try {
    ensurePageLoaded(page("zero", "alpha", "beta", "gamma", "delta"));
    const root = mount(() => <ContextMenu />);
    selectBlock("1"); extendSelectionTo("2");
    openContextMenu(1, 1, "1");
    expect(entryIn(root, "Delete blocks")).toBeTruthy();
    key(init);
    expect(topSelected()).toEqual(["1", "2"]);
    expect(entryIn(root, "Delete blocks")).toBeTruthy();
    moveSelection(1, "shiftKey" in init);
    expect(topSelected()).not.toEqual(["1", "2"]);
    entryIn(root, "Delete blocks")?.click();
    entryIn(root, "Delete block")?.click();
    expect(contextMenu()).toBeNull();
    expect(texts()).toEqual(["zero", "alpha", "beta", "gamma", "delta"]);
  } finally { off(); }
});

it.each(["Delete blocks", "H2", "Collapse all"])("%s refuses when the blocks its menu opened on are no longer selected", name => {
  ensurePageLoaded(page("alpha", "beta", "gamma"));
  const root = mount(() => <ContextMenu />);
  selectBlock("0"); extendSelectionTo("1");
  openContextMenu(1, 1, "0");
  const title = name === "H2" ? "Heading 2" : name;
  expect(entryIn(root, title) ?? entryIn(root, name)).toBeTruthy();
  reloadPage(page("alpha", "arrived", "beta", "gamma"));
  (entryIn(root, name) ?? entryIn(root, title) ?? entryIn(root, "Delete block"))!.click();
  expect(texts()).toEqual(["alpha", "arrived", "beta", "gamma"]);
  expect(toasts().map(toast => toast.message)).toEqual([expect.stringContaining("This block changed elsewhere")]);
  expect(undo()).toBe(false);
});

it("Use for new journals refuses a template that replaced the one its menu opened on", async () => {
  const template = (name: string) => {
    const dto = page(`text ${name}\ntemplate:: ${name}`);
    return { ...dto, blocks: dto.blocks.map(block => ({ ...block, properties: [["template", name]] as [string, string][] })) };
  };
  setGraphMeta({ root: "/g", default_journal_template: null } as never);
  const write = vi.spyOn(backend(), "setDefaultJournalTemplate").mockResolvedValue(undefined as never);
  try {
    ensurePageLoaded(template("A"));
    const root = mount(() => <ContextMenu />);
    openContextMenu(1, 1, "0");
    reloadPage(template("B"));
    entryIn(root, "Use for new journals")!.click();
    await new Promise(resolve => setTimeout(resolve));
    expect(write).not.toHaveBeenCalled();
    expect(toasts().map(toast => toast.message)).toEqual([expect.stringContaining("This block changed elsewhere")]);
    openContextMenu(1, 1, "0");
    entryIn(root, "Use for new journals")!.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith("B"));
  } finally { setGraphMeta(null); }
});

it.each(["Shift+Down", "Shift+click"])("%s after a block arrived inside a range starts again from its first block", how => {
  const off = installKeybindings();
  try {
    ensurePageLoaded(page("alpha", "beta", "gamma"));
    const root = mount(() => <For each={loadedPage("P")!.roots}>{id => <Block id={id} />}</For>);
    const extend = (id: string) => {
      if (how === "Shift+Down") return key({ key: "ArrowDown", shiftKey: true });
      root.querySelector(`.ls-block[data-block-id="${id}"] .block-content`)!
        .dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, shiftKey: true }));
      document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
    };
    selectBlock("0"); extendSelectionTo("1");
    reloadPage(page("alpha", "arrived", "beta", "gamma"));
    expect(topSelected()).toEqual([]);
    key({ key: "Tab", shiftKey: true });
    key({ key: "Delete" });
    expect(texts()).toEqual(["alpha", "arrived", "beta", "gamma"]);
    extend("3");
    expect(topSelected()).toEqual(["0", "1", "2", "3"]);

    // The first block keeps its place in later outside changes too.
    selectBlock("0"); extendSelectionTo("1");
    reloadPage(page("alpha", "again", "arrived", "beta", "gamma"));
    expect(topSelected()).toEqual([]);
    reloadPage(page("above", "alpha", "again", "beta", "gamma"));
    expect(topSelected()).toEqual([]);
    extend("4");
    expect(topSelected()[0]).toBe("1");
  } finally { off(); }
});

it.each(["local", "foreign"])("a cell selected in this window: %s Delete and paste", async side => {
  const cell = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, collapsed: false, children });
  ensurePageLoaded({ ...page("x"), blocks: [{ ...cell("g", "Grid\ntine.view:: grid", [cell("r", "", [cell("c0", "A"), cell("c1", "B")])]),
    properties: [["tine.view", "grid"]] as [string, string][] }] });
  const iframe = document.createElement("iframe");
  document.body.append(iframe);
  const win = iframe.contentWindow! as Window & typeof globalThis;
  const close = registerWindow("second", win), off = installKeybindings();
  try {
    const root = mount(() => <Block id="g" />);
    await vi.waitFor(() => expect(root.querySelector('.sheet-cell[data-block-id="c1"]')).toBeTruthy());
    const surfaceId = root.querySelector<HTMLElement>('.sheet-cell[data-block-id="c1"]')!.dataset.sheetSurfaceId!;
    const target = side === "foreign" ? win : window;
    for (const press of [
      () => new target.KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }),
      () => Object.defineProperty(new target.Event("paste", { bubbles: true, cancelable: true }), "clipboardData", { value: { getData: () => "Z" } }),
    ]) {
      selectCells({ kind: "cell", gridId: "g", row: 0, col: 1, surfaceId });
      const before = node("c1").raw;
      target.document.body.dispatchEvent(press());
      if (side === "foreign") {
        expect(cellSel()).toBeNull();
        expect(node("c1").raw).toBe(before);
      } else expect(node("c1").raw).not.toBe(before);
      expect(node("c0").raw).toBe("A");
    }
    expect(undo()).toBe(side === "local");
  } finally { off(); close(); iframe.remove(); }
});

it.each([
  ["source", false], ["ref", false], ["query", false], ["query", true],
] as const)("a date picked from a %s line (child of a result: %s) goes to its own block or nowhere", async (surface, nested) => {
  const task = (text: string) => `TODO ${text}\nSCHEDULED: <2026-10-14 Wed>`;
  const source = (...texts: string[]) => {
    const plain = page(...texts.map(task));
    const dto = { ...plain, blocks: plain.blocks.map(block => ({ ...block, marker: "TODO", scheduled: "2026-10-14 Wed" })) };
    if (!nested) return dto;
    return { ...dto, blocks: [{ id: uuid, raw: `Parent\nid:: ${uuid}`, has_id: true, collapsed: false, children: dto.blocks }] };
  };
  const first = source("alpha", "beta");
  vi.spyOn(backend(), "getPage").mockResolvedValue(first as never);
  ensurePageLoaded(first as never);
  const root = mount(() => <>{surface === "source" ? <Block id="1" />
    : <LiveRefGroup page="P" kind="page" path={first.id} surface={surface} eager stamp={first.stamp} blocks={structuredClone(first.blocks) as BlockDto[]} />}
    <DatePicker /></>);
  const pick = async () => {
    const chip = () => root.querySelector<HTMLElement>('.ls-block:not(.ref-block)[data-block-id="1"] .date-chip.scheduled');
    await vi.waitFor(() => expect(chip()).toBeTruthy());
    chip()!.click();
    document.querySelector<HTMLElement>('[data-day="20"]')!.click();
  };
  const done = () => [...document.querySelectorAll<HTMLElement>(".dp-btn")].find(el => el.textContent === "Done")!.click();
  const raws = () => ["0", "1", "2"].map(id => node(id)?.raw);

  await pick();
  reloadPage(source("first", "alpha", "beta") as never);
  done();
  expect(raws()).toEqual([task("first"), task("alpha"), "TODO beta\nSCHEDULED: <2026-10-20 Tue>"]);
  expect(datePicker()).toBeNull();
  expect(undo()).toBe(true);
  expect(raws()).toEqual(["first", "alpha", "beta"].map(task));

  reloadPage(first as never);
  await pick();
  reloadPage(source("alpha", "gamma") as never);
  done();
  expect(raws()).toEqual([task("alpha"), task("gamma"), undefined]);
  expect(datePicker()).not.toBeNull();
  expect(toasts().map(toast => toast.message)).toEqual([expect.stringContaining("This block changed elsewhere")]);
  expect(undo()).toBe(false);
});

import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { editorIn, maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createMemo, createSignal, Show, untrack, type ComponentProps, type JSX } from "solid-js";
import { Block } from "../render/BlockView";
import { ContextMenu } from "../actions/ContextMenu";
import { __sheetBoardTestHooks, SheetBoard as ActualSheetBoard } from "./SheetBoard";
import * as resultActions from "../query/QueryResultTask";
import { initParser } from "../text/parse";
import { blockProperty, resetStore, setRaw, undo } from "../document";
import { hasSelection, cellSel, cellOwner, topSelected } from "../actions";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { closeContextMenu, closeFormulaEditor, contextMenu as openedMenu, formulaEditor, openSheetContextMenu, setWorkflow } from "../ui";
import { setToasts, toasts } from "../toasts";
import { msg } from "../i18n";
import { cellForBlockId, handleCellSelectionKey, resetCellSelectionForTests, setCellSel, startCellEditing } from "./selection";
import { installBlockSelectionDrag } from "../actions/blockDrag";
import type { BlockDto, RefGroup } from "../types";
import { loadSingle } from "../document/workingSet";
import { facetsOf } from "../text";
import { backend } from "../interface/backend";
import { installKeybindings } from "../actions/keybindings";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { clearTransientLayersForTest, registerTransientLayer } from "../actions/transientLayers";
import { ResultsTicket } from "../document/queryResultsEpoch";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { DRAG_SELECTION_CLASS } from "../actions/dragSelectionGuard";

const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null, markDirty: vi.fn(), persistTransfer: vi.fn(async () => true) }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : key === "persistTransfer" ? saveFixture.persistTransfer : saveFixture.actual?.[key as string],
  has: () => true,
}));
// These widget fixtures supply engine answers directly and isolate publication.
function SheetBoard(props: ComponentProps<typeof ActualSheetBoard>): JSX.Element {
  const groups = createMemo(() => {
    const next = props.groups;
    if (next) untrack(() => ResultsTicket.capture().adopt(next));
    return next;
  });
  return <ActualSheetBoard {...props} groups={groups()} />;
}

beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await initParser();
});

afterEach(() => {
  clearTransientLayersForTest();
  __sheetBoardTestHooks.onGroupingRowWalk = undefined;
  __sheetBoardTestHooks.onPointIndexRow = undefined;
  vi.restoreAllMocks();
  closeContextMenu();
  resetCellSelectionForTests();
  resetStore();
  setToasts([]);
  setWorkflow("todo");
  document.body.innerHTML = "";
});

beforeEach(() => {
  setWorkflow("todo");
});

it("keeps a query open after drag motion and opens the source on a genuine click", () => {
  loadBoardDoc();
  const open = vi.spyOn(resultActions, "openQueryResult").mockImplementation(() => {});
  const { root, dispose } = mount(() => <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={queryGroups(["todo"])} />);
  const oldElementFromPoint = document.elementFromPoint;
  try {
    const card = root.querySelector<HTMLElement>('[data-block-id="todo"]')!;
    Object.defineProperty(document, "elementFromPoint", { configurable: true, writable: true, value: () => card.closest(".sheet-board-column") });
    card.dispatchEvent(pointer("pointerdown", 10, 10));
    window.dispatchEvent(pointer("pointermove", 30, 30));
    window.dispatchEvent(pointer("pointerup", 30, 30));
    card.click();
    expect(open).not.toHaveBeenCalled();
    card.dispatchEvent(pointer("pointerdown", 10, 10));
    window.dispatchEvent(pointer("pointerup", 10, 10));
    card.click();
    expect(open).toHaveBeenCalledTimes(1);
  } finally {
    Object.defineProperty(document, "elementFromPoint", { configurable: true, writable: true, value: oldElementFromPoint });
    dispose();
  }
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  return { root, dispose };
}

function page(roots: string[]): FeedPage {
  return {
    name: "Sheet",
    kind: "page",
    title: "Sheet",
    preBlock: null,
    roots,
    format: "md",
    readOnly: false,
    guide: false, ...pageNow(),
  };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function loadBoardDoc(todoRaw = "TODO Write tests\nowner:: Codex") {
  setDoc({
    byId: {
      board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null, ["todo", "doing", "plain"]),
      todo: node("todo", todoRaw, "board"),
      doing: node("doing", "DOING Implement board", "board"),
      plain: node("plain", "No marker", "board"),
    },
    pages: [page(["board"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function loadTagBoard(rows: Record<string, string>) {
  const ids = Object.keys(rows);
  setDoc({
    byId: {
      board: node("board", "Board\ntine.view:: board\ntine.group-by:: tags", null, ids),
      ...Object.fromEntries(ids.map((id) => [id, node(id, rows[id], "board")])),
    },
    pages: [page(["board"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

/** The same board as the page loader builds it from disk: every block carries the backend's reading of its text. */
function loadSavedTagBoard(rows: Record<string, string>) {
  const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => {
    const { marker, priority, headingLevel, scheduled, deadline, tags, properties } = facetsOf(raw, "md");
    return { id, raw, collapsed: false, children, has_id: false, marker: marker ?? undefined, priority: priority ?? undefined,
      heading_level: headingLevel ?? undefined, scheduled: scheduled ?? undefined, deadline: deadline ?? undefined, tags, properties };
  };
  const children = Object.entries(rows).map(([id, raw]) => block(id, raw));
  loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, format: "md",
    blocks: [block("board", "Board\ntine.view:: board\ntine.group-by:: tags", children)] });
}

function keydown(key: string, init: Partial<KeyboardEvent> = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", {
    key,
    code: key.startsWith("Arrow") ? key : "",
    bubbles: true,
    cancelable: true,
    ctrlKey: init.ctrlKey ?? false,
    metaKey: init.metaKey ?? false,
    shiftKey: init.shiftKey ?? false,
    altKey: init.altKey ?? false,
  });
}

function pointer(type: string, x: number, y: number, pointerId = 1): Event {
  const event = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y });
  Object.defineProperty(event, "pointerId", { value: pointerId });
  return event;
}

function contextMenu(target: EventTarget): MouseEvent {
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 20, clientY: 30 });
  target.dispatchEvent(event);
  return event;
}

function tick(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function queryGroups(ids: string[]): RefGroup[] {
  const groups: RefGroup[] = [{
    page: "Sheet",
    kind: "page",
    blocks: ids.map((id) => ({
      id,
      raw: doc.byId[id].raw,
      collapsed: false,
      children: [],
    })), ...readNow(),
  }];
  return ResultsTicket.capture().adopt(groups) ?? groups;
}

function boardColumnBlockIds(root: ParentNode, col: number): string[] {
  return [...root.querySelectorAll(`[data-board-col="${col}"] [data-block-id]`)]
    .map((card) => (card as HTMLElement).dataset.blockId ?? "");
}

describe("SheetBoard", () => {
  it("keeps a same-UUID journal twin DTO-only when the page twin is preloaded", async () => {
    const shared = "same-id";
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
        [shared]: { ...node(shared, "TODO Loaded page row", null), page: "Twin" },
      },
      pages: [
        page(["board"]),
        { ...page([shared]), name: "Twin", title: "Twin", kind: "page" },
      ],
      feed: ["Sheet"], loaded: true,
    });
    const groups: RefGroup[] = [
      { page: "Twin", kind: "page", blocks: [{ id: shared, raw: "TODO Page DTO", collapsed: false, children: [] }], ...readNow() },
      { page: "Twin", kind: "journal", format: "md", blocks: [{ id: shared, raw: "DOING Journal DTO", marker: "DOING", collapsed: false, children: [] }], ...readNow() },
    ];
    ResultsTicket.capture().adopt(groups);
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups} />
    ));
    expect(document.body.textContent).toContain("Loaded page row");
    expect(document.body.textContent).toContain("Journal DTO");
    const doingColumn = [...root.querySelectorAll<HTMLElement>(".sheet-board-column")].find(
      (column) => column.querySelector(".sheet-board-header span")?.textContent === "DOING"
    )!;
    expect([...doingColumn.querySelectorAll<HTMLElement>(".sheet-board-card")].map((card) => card.textContent?.trim()))
      .toEqual(["Journal DTO"]);
    const journalCard = doingColumn.querySelector<HTMLElement>(`[data-block-id="${shared}"]`)!;

    expect(startCellEditing({ gridId: "board", surfaceId: "main", row: 0, col: 1 })).toBe(false);

    journalCard.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
    await tick();
    expect(maybeEditorIn(root)).toBeNull();
    journalCard.click();
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(doc.byId[shared].raw).toBe("TODO Loaded page row");
    dispose();
  });

  it("paginates same-UUID page and journal twins by composite row identity", () => {
    const shared = "same-id";
    const filler = Array.from({ length: 199 }, (_, i) => ({
      id: `f${i}`,
      raw: `TODO Filler ${i}`,
      collapsed: false,
      children: [],
    }));
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
        [shared]: { ...node(shared, "TODO Loaded page row", null), page: "Twin" },
      },
      pages: [page(["board"]), { ...page([shared]), name: "Twin", title: "Twin", kind: "page" }],
      feed: ["Sheet"],
      loaded: true,
    });
    const groups: RefGroup[] = [
      {
        page: "Twin",
        kind: "page",
        blocks: [{ id: shared, raw: "TODO Page DTO", collapsed: false, children: [] }, ...filler], ...readNow(),
      },
      {
        page: "Twin",
        kind: "journal",
        blocks: [{ id: shared, raw: "DOING Journal DTO", marker: "DOING", collapsed: false, children: [] }], ...readNow(),
      },
    ];
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups} />
    ));

    expect(document.body.textContent).not.toContain("Journal DTO");
    (root.querySelector(".sheet-load-more") as HTMLButtonElement).click();
    expect(document.body.textContent).toContain("Journal DTO");
    dispose();
  });

  it("changes group-by from the board context menu submenu and undo restores it", async () => {
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null, ["todo", "doing", "plain"]),
        todo: node("todo", "TODO Write tests #alpha\nowner:: Codex", "board"),
        doing: node("doing", "DOING Implement board #beta", "board"),
        plain: node("plain", "No marker", "board"),
      },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const { root, dispose } = mount(() => (
      <>
        <Block id="board" />
        <ContextMenu />
      </>
    ));

    const board = root.querySelector(".sheet-board") as HTMLElement | null;
    expect(board).not.toBeNull();
    contextMenu(board!);

    const submenu = [...document.querySelectorAll(".ctx-submenu")].find((el) =>
      el.textContent?.includes("Group by")
    ) as HTMLElement | undefined;
    expect(submenu).toBeTruthy();
    const items = [...submenu!.querySelectorAll(".ctx-submenu-menu > .ctx-item")] as HTMLElement[];
    expect(items.map((el) => el.textContent?.trim())).toEqual(["✓ State", "Priority", "Tags", "owner"]);
    expect(items[0].classList.contains("ctx-active")).toBe(true);

    items.find((el) => el.textContent?.trim() === "Tags")!.click();
    await tick();

    expect(blockProperty("board", "tine.group-by")).toBe("tags");
    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "alpha1",
      "beta1",
      "(none)1",
    ]);

    undo();
    await tick();

    expect(blockProperty("board", "tine.group-by")).toBe("state");
    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "TODO1",
      "DOING1",
      "DONE0",
      "(none)1",
    ]);

    dispose();
  });

  it("the board group menu and dropdown use the same declared spelling", () => {
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: prop:STATUS\ntine.fields:: status=enum:open,done", null, ["a", "b"]),
        a: node("a", "First\nStatus:: open", "board"),
        b: node("b", "Second\nstatus:: done", "board"),
      },
      pages: [page(["board"])], feed: ["Sheet"], loaded: true,
    });
    const { root, dispose } = mount(() => <><Block id="board" /><ContextMenu /></>);
    const dropdown = root.querySelector<HTMLSelectElement>(".sheet-board-groupby")!;
    expect(dropdown.value).toBe("prop:status");
    expect([...dropdown.options].filter(option => option.value.startsWith("prop:")).map(option => option.textContent)).toEqual(["status"]);
    contextMenu(root.querySelector<HTMLElement>(".sheet-board")!);
    const active = document.querySelector(".ctx-submenu-menu > .ctx-active");
    expect(active?.textContent?.trim()).toBe("✓ status");
    dispose();
  });

  it("header group-by select writes the property and regroups", async () => {
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null, ["a", "b", "plain"]),
        a: node("a", "TODO [#A] Write tests", "board"),
        b: node("b", "DOING [#B] Implement board", "board"),
        plain: node("plain", "No priority", "board"),
      },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const { root, dispose } = mount(() => <Block id="board" />);
    const select = root.querySelector(".sheet-board-groupby") as HTMLSelectElement | null;
    expect(select).not.toBeNull();
    expect(select!.value).toBe("state");

    select!.value = "priority";
    select!.dispatchEvent(new Event("change", { bubbles: true }));
    await tick();

    expect(blockProperty("board", "tine.group-by")).toBe("priority");
    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "[#A]1",
      "[#B]1",
      "[#C]0",
      "(none)1",
    ]);

    dispose();
  });

  it("group-by submenu is gated to board sheet context menus", async () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <ContextMenu />);

    openSheetContextMenu(20, 30, "board", "grid", () => ({ rowSource: "children" }));
    await tick();
    expect(document.body.textContent).not.toContain("Group by");

    openSheetContextMenu(20, 30, "board", "table", () => ({ rowSource: "children" }));
    await tick();
    expect(document.body.textContent).not.toContain("Group by");
    expect(root.querySelector(".sheet-board-groupby")).toBeNull();

    dispose();
  });

  it("the menu does not restructure by a property that is gone since it opened", async () => {
    loadBoardDoc();
    const { dispose } = mount(() => <ContextMenu />);
    openSheetContextMenu(20, 30, "board", "board", () => ({ rowSource: "children", groupBy: "state" }));
    await tick();
    const choice = [...document.querySelectorAll<HTMLElement>(".ctx-submenu-menu > .ctx-item")].find((el) => el.textContent?.trim() === "owner")!;
    setRaw("todo", "TODO Write tests");
    choice.click();
    expect(doc.byId.board.children).toEqual(["todo", "doing", "plain"]);
    expect(toasts().map((toast) => toast.text)).toEqual([msg("document-block-changed")]);
    setToasts([]);
    dispose();
  });

  const pressRow = (label: string) => [...document.querySelectorAll<HTMLElement>(".ctx-menu .ctx-item")]
    .find((el) => el.textContent?.trim() === label)!.click();
  const openBoardMenu = () => {
    loadBoardDoc();
    const mounted = mount(() => <><Block id="board" /><ContextMenu /></>);
    contextMenu(mounted.root.querySelector(".sheet-board-header")!);
    return mounted;
  };

  it("a row of the sheet's menu acts on the sheet as it is at the click", async () => {
    const { dispose } = openBoardMenu();
    await tick();
    setRaw("board", "Board\ntine.view:: board\ntine.group-by:: state\ntine.filter:: owner = \"Codex\"");
    await tick();
    pressRow("Edit filter…");
    expect(formulaEditor()?.expr).toBe('owner = "Codex"');
    closeFormulaEditor();
    dispose();
  });

  it.each([["board", ".sheet-board-header"], ["table", ".sheet-title-header"]])(
    "the menu of a %s works after the sheet is drawn anew, as when a query's answer arrives", async (view, spot) => {
      loadBoardDoc();
      setRaw("board", `Board\ntine.view:: ${view}\ntine.group-by:: state`);
      const [drawing, setDrawing] = createSignal(1);
      const { root, dispose } = mount(() => <><Show when={drawing()} keyed>{(_drawing) => <Block id="board" />}</Show><ContextMenu /></>);
      await tick();
      const before = root.querySelector(spot)!;
      contextMenu(before);
      await tick();
      setDrawing(2);
      await tick();
      expect(before.isConnected).toBe(false);
      pressRow("Add formula…");
      expect(toasts()).toEqual([]);
      expect(formulaEditor()?.ownerId).toBe("board");
      closeFormulaEditor();
      dispose();
    });

  it("a row of the sheet's menu does nothing and says so when the sheet is no longer that view", async () => {
    const { dispose } = openBoardMenu();
    await tick();
    setRaw("board", "Board\ntine.view:: table");
    await tick();
    pressRow("Add formula…");
    expect(formulaEditor()).toBeFalsy();
    expect(toasts().map((toast) => toast.text)).toEqual([msg("document-block-changed")]);
    expect(openedMenu()).toBeNull();
    setToasts([]);
    dispose();
  });

  it("groups cards by state with counts and a trailing none column", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);

    const headers = [...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim());
    expect(headers).toEqual(["TODO1", "DOING1", "DONE0", "(none)1"]);

    dispose();
  });

  it("orders prop enum group columns by the declared schema before extras and none", () => {
    setDoc({
      byId: {
        board: node(
          "board",
          "Board\ntine.view:: board\ntine.group-by:: prop:status\ntine.fields:: status=enum:todo,doing,done",
          null,
          ["done", "blocked", "plain"]
        ),
        done: node("done", "Finished\nstatus:: done", "board"),
        blocked: node("blocked", "Blocked\nstatus:: blocked", "board"),
        plain: node("plain", "No status", "board"),
      },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const { root, dispose } = mount(() => <Block id="board" />);

    const headers = [...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim());
    expect(headers).toEqual(["todo0", "doing0", "done1", "blocked1", "(none)1"]);

    dispose();
  });

  it("renders a block highlight color on the card", () => {
    loadBoardDoc("TODO Write tests\nbackground-color:: blue\nowner:: Codex");
    const { root, dispose } = mount(() => <Block id="board" />);

    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement | null;
    expect(card).not.toBeNull();
    expect(card!.style.background).toContain("rgba");

    dispose();
  });

  it("Ctrl+Arrow moves a selected card to the adjacent state column", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);

    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0 });
    const event = keydown("ArrowRight", { ctrlKey: true });

    expect(handleCellSelectionKey(event)).toBe(true);
    expect(doc.byId.todo.raw.split("\n")[0]).toBe("DOING Write tests");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 1 });
    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "TODO0",
      "DOING2",
      "DONE0",
      "(none)1",
    ]);

    dispose();
  });

  it("clears a stable card selection when a query refresh removes that row", async () => {
    loadBoardDoc();
    const [groups, setGroups] = createSignal<RefGroup[]>(queryGroups(["todo", "doing"]));
    const { dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups()} />
    ));
    setCellSel({ gridId: "board", surfaceId: "main", rowId: "page\0Sheet\0todo", row: 0, col: 0 });
    const selected = cellSel();
    expect(selected?.kind === "cell" ? selected.rowId : null).toBe("page\0Sheet\0todo");

    setGroups(queryGroups(["doing"]));
    await tick();

    expect(cellSel()).toBeNull();
    const before = doc.byId.doing.raw;
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(false);
    expect(doc.byId.doing.raw).toBe(before);
    dispose();
  });

  it("rebases a selected card by row identity before the next keyboard move", async () => {
    loadBoardDoc();
    const { dispose } = mount(() => <Block id="board" />);
    setCellSel({ gridId: "board", surfaceId: "main", rowId: "todo", row: 0, col: 0 });

    setRaw("todo", "DOING Write tests\nowner:: Codex", { timetracking: false });
    await tick();

    const selected = cellSel();
    expect(selected?.kind === "cell" ? { row: selected.row, col: selected.col, rowId: selected.rowId } : null)
      .toEqual({ row: 0, col: 1, rowId: "todo" });
    const otherBefore = doc.byId.doing.raw;
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(doc.byId.todo.raw.split("\n")[0]).toBe("DONE Write tests");
    expect(doc.byId.doing.raw).toBe(otherBefore);
    dispose();
  });

  it("uses the cached membership index for repeated navigation in a large query board", () => {
    setDoc({
      byId: { board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null) },
      pages: [page(["board"])], feed: ["Sheet"], loaded: true,
    });
    const blocks = Array.from({ length: 5_000 }, (_, i) => ({
      id: `q${i}`,
      raw: `TODO Row ${i}`,
      collapsed: false,
      children: [],
    }));
    let indexed = 0;
    __sheetBoardTestHooks.onPointIndexRow = () => indexed++;
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={[{ page: "Remote", kind: "page", blocks, ...readNow() }]} />
    ));
    (root.querySelector('[data-block-id="q0"]') as HTMLElement).click();
    expect(indexed).toBe(5_000);
    for (let i = 0; i < 20; i++) handleCellSelectionKey(keydown("ArrowDown"));
    expect(indexed).toBe(5_000);
    dispose();
  });

  it("extends the query window before a refreshed off-window card can move", async () => {
    const target = "live-target";
    const filler = Array.from({ length: 270 }, (_, i) => ({
      id: `f${i}`, raw: `TODO Filler ${i}`, marker: "TODO", collapsed: false, children: [],
    }));
    const live = { id: target, raw: "TODO Target", marker: "TODO", collapsed: false, children: [] };
    const remote: FeedPage = {
      name: "Remote", kind: "page", title: "Remote", preBlock: null, roots: [target],
      format: "md", readOnly: false, guide: false, ...pageNow(),
    };
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
        [target]: { ...node(target, live.raw, null), page: remote.name },
      },
      pages: [page(["board"]), remote], feed: ["Sheet"], loaded: true,
    });
    const group = (blocks: typeof filler): RefGroup[] => [{ page: remote.name, kind: "page", blocks, ...readNow() }];
    const [groups, setGroups] = createSignal(group([live, ...filler]));
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups()} />
    ));
    setCellSel({ gridId: "board", surfaceId: "main", rowId: `page\0Remote\0${target}`, columnId: JSON.stringify("TODO"), row: 0, col: 0 });

    setGroups(group([...filler.slice(0, 260), live, ...filler.slice(260)]));

    const selected = cellSel();
    expect(selected?.kind === "cell" ? selected.row : -1).toBe(260);
    expect(root.querySelector(`[data-block-id="${target}"]`)).not.toBeNull();
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(doc.byId[target].raw.startsWith("DOING Target")).toBe(true);
    expect(root.querySelector(`[data-board-col="1"] [data-block-id="${target}"]`)).not.toBeNull();
    dispose();
  });

  it("clears a stale coordinate-only selection after query pagination resets instead of moving a hidden card", () => {
    const target = "live-target";
    const filler = Array.from({ length: 270 }, (_, i) => ({
      id: `f${i}`, raw: `TODO Filler ${i}`, marker: "TODO", collapsed: false, children: [],
    }));
    const live = { id: target, raw: "TODO Hidden target", marker: "TODO", collapsed: false, children: [] };
    const remote: FeedPage = {
      name: "Remote", kind: "page", title: "Remote", preBlock: null, roots: [target],
      format: "md", readOnly: false, guide: false, ...pageNow(),
    };
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
        [target]: { ...node(target, live.raw, null), page: remote.name },
      },
      pages: [page(["board"]), remote], feed: ["Sheet"], loaded: true,
    });
    const makeGroups = (): RefGroup[] => [{ page: remote.name, kind: "page", blocks: [...filler.slice(0, 260), live, ...filler.slice(260)], ...readNow() }];
    const [groups, setGroups] = createSignal(makeGroups());
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups()} />
    ));
    (root.querySelector(".sheet-load-more") as HTMLButtonElement).click();
    expect(root.querySelector(`[data-block-id="${target}"]`)).not.toBeNull();
    setCellSel({ gridId: "board", surfaceId: "main", row: 260, col: 0 });

    setGroups(makeGroups());
    expect(root.querySelector(`[data-block-id="${target}"]`)).toBeNull();
    const before = doc.byId[target].raw;
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);

    expect(doc.byId[target].raw).toBe(before);
    expect(cellSel()).toBeNull();
    dispose();
  });

  it("uses the 100k membership index for repeated cellForBlock nested-ascent lookups without rescanning", () => {
    const target = "live-target";
    const blocks = Array.from({ length: 100_000 }, (_, i) => ({
      id: i === 0 ? target : `q${i}`,
      has_id: false, // Rust query projection's parser-owned absence fact
      raw: `TODO Row ${i}`,
      marker: "TODO",
      collapsed: false,
      children: [],
    }));
    const remote: FeedPage = {
      name: "Remote", kind: "page", title: "Remote", preBlock: null, roots: [target],
      format: "md", readOnly: false, guide: false, ...pageNow(),
    };
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
        [target]: { ...node(target, "TODO Row 0", null), page: remote.name },
      },
      pages: [page(["board"]), remote], feed: ["Sheet"], loaded: true,
    });
    let indexed = 0;
    __sheetBoardTestHooks.onPointIndexRow = () => indexed++;
    const { dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={[{ page: remote.name, kind: "page", blocks, ...readNow() }]} />
    ));
    expect(indexed).toBe(100_000);
    for (let i = 0; i < 50; i++) {
      expect(cellForBlockId(target, "main")?.rowId).toBe(`page\0Remote\0${target}`);
    }
    expect(indexed).toBe(100_000);
    dispose();
  });

  it("groups by formula values and refuses Ctrl+Arrow moves on the derived axis", () => {
    setDoc({
      byId: {
        board: node(
          "board",
          "Board\ntine.view:: board\ntine.group-by:: formula.big\ntine.formula.big:: points > 2",
          null,
          ["high", "low"]
        ),
        high: node("high", "High\npoints:: 3", "board"),
        low: node("low", "Low\npoints:: 1", "board"),
      },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const { root, dispose } = mount(() => <Block id="board" />);
    const before = doc.byId.high.raw;

    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "true1",
      "false1",
    ]);
    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0 });
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(doc.byId.high.raw).toBe(before);

    dispose();
  });

  it("applies board filters before grouping and shows all cards when a filter is broken", () => {
    setDoc({
      byId: {
        board: node(
          "board",
          "Board\ntine.view:: board\ntine.group-by:: state\ntine.filter:: points > 2",
          null,
          ["high", "low"]
        ),
        high: node("high", "TODO High\npoints:: 3", "board"),
        low: node("low", "DOING Low\npoints:: 1", "board"),
      },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const { root, dispose } = mount(() => <Block id="board" />);

    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "TODO1",
      "DOING0",
      "DONE0",
    ]);
    dispose();

    setDoc("byId", "board", "raw", "Board\ntine.view:: board\ntine.group-by:: state\ntine.filter:: points >");
    const mounted = mount(() => <Block id="board" />);
    expect([...mounted.root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "TODO1",
      "DOING1",
      "DONE0",
    ]);
    const chip = mounted.root.querySelector(".sheet-filter-error") as HTMLElement | null;
    expect(chip?.getAttribute("title")).toContain("Filter parse error");

    mounted.dispose();
  });

  it("dragging a card to another column writes only that card marker", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;

    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));
    window.dispatchEvent(pointer("pointerup", 12, 0));

    expect(doc.byId.todo.raw.split("\n")[0]).toBe("DOING Write tests");
    expect(doc.byId.doing.raw.split("\n")[0]).toBe("DOING Implement board");

    document.elementFromPoint = prevElementFromPoint;
    dispose();
  });

  it.each(["textarea", "block editor", "window"])("GH #756: handles %s blur during a card press", async (focusSource) => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    loadBoardDoc();
    setDoc("byId", "outside", node("outside", "Outside editor", null));
    setDoc("pages", 0, "roots", ["outside", "board"]);
    const { root, dispose } = mount(() => <><textarea data-outside-editor /><Block id="outside" /><Block id="board" /></>);
    const previous = document.elementFromPoint;
    try {
      if (focusSource === "block editor") {
        startEditing("outside");
        await tick();
      }
      const editor = focusSource === "block editor" ? editorIn(root).element : root.querySelector<HTMLTextAreaElement>("[data-outside-editor]")!;
      editor.focus();
      expect(document.activeElement).toBe(editor);
      const card = root.querySelector<HTMLElement>('.sheet-board-card[data-block-id="todo"]')!;
      const target = root.querySelector<HTMLElement>('[data-board-col="1"]')!;
      document.elementFromPoint = () => target;
      card.dispatchEvent(pointer("pointerdown", 0, 0));
      expect(document.documentElement.classList.contains(DRAG_SELECTION_CLASS)).toBe(false);
      // Browser default focus transfer happens after pointerdown. jsdom needs
      // it explicitly; block blur also disposes its actual editing surface.
      editor.blur();
      if (focusSource === "block editor") {
        await tick();
        expect(editingId()).toBeNull();
        expect(maybeEditorIn(root)).toBeNull();
      }
      const range = document.createRange();
      range.selectNodeContents(card);
      window.getSelection()!.addRange(range);
      window.dispatchEvent(pointer("pointermove", 12, 0));
      expect(document.body.querySelector(".sheet-board-drag-ghost")).not.toBeNull();
      expect(document.documentElement.classList.contains(DRAG_SELECTION_CLASS)).toBe(true);
      expect(window.getSelection()!.rangeCount).toBe(0);
      if (focusSource === "window") window.dispatchEvent(new Event("blur"));
      window.dispatchEvent(pointer("pointerup", 12, 0));
      expect(doc.byId.todo.raw.split("\n")[0]).toBe(focusSource === "window" ? "TODO Write tests" : "DOING Write tests");
      expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
      expect(document.documentElement.classList.contains(DRAG_SELECTION_CLASS)).toBe(false);
    } finally {
      document.elementFromPoint = previous;
      dispose();
    }
  });

  it("keeps only the latest pointer drag session active across Board instances", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => (
      <>
        <SheetBoard ownerId="board" rowSource="children" groupBy="state" />
        <SheetBoard ownerId="board" rowSource="children" groupBy="state" />
      </>
    ));
    const boards = root.querySelectorAll(".sheet-board");
    const todo = boards[0].querySelector('[data-block-id="todo"]') as HTMLElement;
    const doing = boards[1].querySelector('[data-block-id="doing"]') as HTMLElement;
    const doingColumn = boards[0].querySelector('[data-board-col="1"]') as HTMLElement;
    const doneColumn = boards[1].querySelector('[data-board-col="2"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = (x) => x >= 200 ? doneColumn : doingColumn;

    try {
      todo.dispatchEvent(pointer("pointerdown", 0, 0, 11));
      window.dispatchEvent(pointer("pointermove", 12, 0, 11));
      expect(document.body.querySelectorAll(".sheet-board-drag-ghost")).toHaveLength(1);

      doing.dispatchEvent(pointer("pointerdown", 100, 0, 22));
      expect(document.body.querySelectorAll(".sheet-board-drag-ghost")).toHaveLength(0);

      window.dispatchEvent(pointer("pointerup", 12, 0, 11));
      expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
      expect(doc.byId.doing.raw.split("\n")[0]).toBe("DOING Implement board");

      window.dispatchEvent(pointer("pointermove", 212, 0, 22));
      window.dispatchEvent(pointer("pointerup", 212, 0, 22));
      expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
      expect(doc.byId.doing.raw.split("\n")[0]).toBe("DONE Implement board");
    } finally {
      document.elementFromPoint = prevElementFromPoint;
      dispose();
    }
  });

  it("rejects a drop column belonging to a duplicate Board surface", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => (
      <>
        <SheetBoard ownerId="board" rowSource="children" groupBy="state" />
        <SheetBoard ownerId="board" rowSource="children" groupBy="state" />
      </>
    ));
    const boards = root.querySelectorAll(".sheet-board");
    const sourceCard = boards[0].querySelector('[data-block-id="todo"]') as HTMLElement;
    const foreignTarget = boards[1].querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => foreignTarget;

    try {
      sourceCard.dispatchEvent(pointer("pointerdown", 0, 0, 31));
      window.dispatchEvent(pointer("pointermove", 12, 0, 31));
      window.dispatchEvent(pointer("pointerup", 12, 0, 31));

      expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
      expect(foreignTarget.classList.contains("sheet-board-drop")).toBe(false);
    } finally {
      document.elementFromPoint = prevElementFromPoint;
      dispose();
    }
  });

  it("re-hit-tests the pointerup position instead of dropping on a stale move target", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const outside = document.createElement("div");
    document.body.appendChild(outside);
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = (x) => x < 20 ? target : outside;

    try {
      card.dispatchEvent(pointer("pointerdown", 0, 0, 41));
      window.dispatchEvent(pointer("pointermove", 12, 0, 41));
      window.dispatchEvent(pointer("pointerup", 30, 0, 41));

      expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
      expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
    } finally {
      document.elementFromPoint = prevElementFromPoint;
      outside.remove();
      dispose();
    }
  });

  it("ignores move and release events from a pointer that does not own the drag", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;

    try {
      card.dispatchEvent(pointer("pointerdown", 0, 0, 51));
      window.dispatchEvent(pointer("pointermove", 12, 0, 51));
      window.dispatchEvent(pointer("pointermove", 20, 0, 52));
      window.dispatchEvent(pointer("pointerup", 20, 0, 52));

      expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
      expect(document.body.querySelector(".sheet-board-drag-ghost")).not.toBeNull();

      window.dispatchEvent(pointer("pointerup", 12, 0, 51));
      expect(doc.byId.todo.raw.split("\n")[0]).toBe("DOING Write tests");
      expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
    } finally {
      document.elementFromPoint = prevElementFromPoint;
      dispose();
    }
  });

  it("cancels without mutation when the initiating pointer loses capture", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;

    try {
      card.dispatchEvent(pointer("pointerdown", 0, 0, 61));
      window.dispatchEvent(pointer("pointermove", 12, 0, 61));
      card.dispatchEvent(pointer("lostpointercapture", 12, 0, 61));

      expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
      expect(document.body.classList.contains("sheet-board-dragging")).toBe(false);
      window.dispatchEvent(pointer("pointerup", 12, 0, 61));
      expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
    } finally {
      document.elementFromPoint = prevElementFromPoint;
      dispose();
    }
  });

  it("shows a floating drag ghost and lets the shared dispatcher cancel it before a lower layer", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const uninstall = installKeybindings();
    let lowerDismissals = 0;
    const lowerRoot = document.createElement("button");
    document.body.append(lowerRoot);
    const unregisterLower = registerTransientLayer({
      id: "sheet-board-drag-lower",
      root: () => lowerRoot,
      dismiss: () => { lowerDismissals += 1; return true; },
    });
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;
    const releasePointerCapture = vi.fn();
    card.setPointerCapture = vi.fn();
    card.hasPointerCapture = vi.fn(() => true);
    card.releasePointerCapture = releasePointerCapture;

    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));

    const ghost = document.body.querySelector(".sheet-board-drag-ghost") as HTMLElement | null;
    expect(ghost).not.toBeNull();
    expect(ghost!.style.transform).toContain("translate(22px, 10px)");
    expect(document.body.classList.contains("sheet-board-dragging")).toBe(true);

    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    card.dispatchEvent(escape);

    expect(escape.defaultPrevented).toBe(true);
    expect(lowerDismissals).toBe(0);
    expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
    expect(document.body.classList.contains("sheet-board-dragging")).toBe(false);
    expect(doc.byId.todo.raw.split("\n")[0]).toBe("TODO Write tests");
    expect(releasePointerCapture).toHaveBeenCalledWith(1);
    card.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(lowerDismissals).toBe(1);

    document.elementFromPoint = prevElementFromPoint;
    unregisterLower();
    uninstall();
    dispose();
  });

  it.each([
    ["composing", { composing: true, keyCode: undefined }],
    ["keyCode 229", { composing: false, keyCode: 229 }],
  ] as const)("keeps a board drag active for %s Escape", (_name, variant) => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const uninstall = installKeybindings();
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;

    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));
    expect(document.body.querySelector(".sheet-board-drag-ghost")).not.toBeNull();

    const event = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    if (variant.composing) Object.defineProperty(event, "isComposing", { value: true });
    if (variant.keyCode != null) Object.defineProperty(event, "keyCode", { value: variant.keyCode });
    card.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
    expect(document.body.querySelector(".sheet-board-drag-ghost")).not.toBeNull();

    card.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
    document.elementFromPoint = prevElementFromPoint;
    uninstall();
    dispose();
  });

  it("cancels and cleans a drag when a query refresh hides the card beyond pagination", () => {
    const targetId = "live-target";
    const filler = Array.from({ length: 270 }, (_, i) => ({
      id: `f${i}`, raw: `TODO Filler ${i}`, marker: "TODO", collapsed: false, children: [],
    }));
    const targetDto = { id: targetId, raw: "TODO Target", marker: "TODO", collapsed: false, children: [] };
    const remote: FeedPage = {
      name: "Remote", kind: "page", title: "Remote", preBlock: null, roots: [targetId],
      format: "md", readOnly: false, guide: false, ...pageNow(),
    };
    setDoc({
      byId: {
        board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
        [targetId]: { ...node(targetId, targetDto.raw, null), page: remote.name },
      },
      pages: [page(["board"]), remote], feed: ["Sheet"], loaded: true,
    });
    const group = (blocks: typeof filler): RefGroup[] => [{ page: remote.name, kind: "page", blocks, ...readNow() }];
    const [groups, setGroups] = createSignal(group([targetDto, ...filler]));
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups()} />
    ));
    const card = root.querySelector(`[data-block-id="${targetId}"]`) as HTMLElement;
    const targetColumn = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => targetColumn;

    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));
    expect(document.body.querySelector(".sheet-board-drag-ghost")).not.toBeNull();

    setGroups(group([...filler.slice(0, 260), targetDto, ...filler.slice(260)]));
    expect(root.querySelector(`[data-block-id="${targetId}"]`)).toBeNull();
    expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
    expect(document.body.classList.contains("sheet-board-dragging")).toBe(false);
    const before = doc.byId[targetId].raw;
    window.dispatchEvent(pointer("pointermove", 20, 0));
    window.dispatchEvent(pointer("pointerup", 20, 0));
    expect(doc.byId[targetId].raw).toBe(before);
    expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();

    document.elementFromPoint = prevElementFromPoint;
    dispose();
  });

  it("cancels and cleans a drag when group-by changes before pointerup", () => {
    loadBoardDoc();
    const [group, setGroup] = createSignal("state");
    const { root, dispose } = mount(() => (
      <SheetBoard ownerId="board" rowSource="children" groupBy={group()} />
    ));
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const targetColumn = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => targetColumn;

    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));
    expect(document.body.querySelector(".sheet-board-drag-ghost")).not.toBeNull();

    setGroup("priority");
    expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();
    expect(document.body.classList.contains("sheet-board-dragging")).toBe(false);
    const before = doc.byId.todo.raw;
    window.dispatchEvent(pointer("pointermove", 20, 0));
    window.dispatchEvent(pointer("pointerup", 20, 0));
    expect(doc.byId.todo.raw).toBe(before);
    expect(document.body.querySelector(".sheet-board-drag-ghost")).toBeNull();

    document.elementFromPoint = prevElementFromPoint;
    dispose();
  });

  it("does not start outline multi-block selection from a board card drag origin", () => {
    loadBoardDoc();
    const { root, dispose } = mount(() => <Block id="board" />);
    const uninstall = installBlockSelectionDrag();
    const card = root.querySelector('[data-block-id="todo"]') as HTMLElement;
    const over = document.createElement("div");
    over.className = "ls-block";
    over.dataset.blockId = "doing";
    document.body.appendChild(over);
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => over;

    try {
      card.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      document.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, cancelable: true, buttons: 1, clientX: 12, clientY: 0 }));
      document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 0 }));

      expect(hasSelection()).toBe(false);
    } finally {
      document.elementFromPoint = prevElementFromPoint;
      uninstall();
      dispose();
    }
  });

  it("renders tag boards with duplicated multi-tag cards and a none column", () => {
    loadTagBoard({
      multi: "Read #alpha #beta",
      empty: "No tags",
      beta: "Beta only #beta",
    });
    const { root, dispose } = mount(() => <Block id="board" />);

    const headers = [...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim());
    expect(headers).toEqual(["alpha1", "beta2", "(none)1"]);
    expect(root.querySelectorAll('[data-block-id="multi"]')).toHaveLength(2);
    expect(root.querySelector('[data-board-col="2"] [data-block-id="empty"]')).not.toBeNull();

    dispose();
  });

  it("groups tag boards in one row walk while preserving multi-tag membership and order", () => {
    loadTagBoard({
      alphaBeta: "Alpha beta #alpha #beta",
      gamma: "Gamma #gamma",
      none: "No tags",
      betaDeltaAlpha: "Beta delta alpha #beta #delta #alpha",
      delta: "Delta #delta",
      gammaBeta: "Gamma beta #gamma #beta",
    });
    const walked: string[] = [];
    __sheetBoardTestHooks.onGroupingRowWalk = (rowId) => walked.push(rowId);

    const { root, dispose } = mount(() => <Block id="board" />);

    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "alpha2",
      "beta3",
      "gamma2",
      "delta2",
      "(none)1",
    ]);
    expect(boardColumnBlockIds(root, 0)).toEqual(["alphaBeta", "betaDeltaAlpha"]);
    expect(boardColumnBlockIds(root, 1)).toEqual(["alphaBeta", "betaDeltaAlpha", "gammaBeta"]);
    expect(boardColumnBlockIds(root, 2)).toEqual(["gamma", "gammaBeta"]);
    expect(boardColumnBlockIds(root, 3)).toEqual(["betaDeltaAlpha", "delta"]);
    expect(boardColumnBlockIds(root, 4)).toEqual(["none"]);
    expect(walked).toEqual(["alphaBeta", "gamma", "none", "betaDeltaAlpha", "delta", "gammaBeta"]);

    dispose();
  });

  describe.each(["drag", "key"] as const)("a tag move by %s that would damage the card's text", (how) => {
    const uuid = "6512a0f0-0000-4000-8000-000000000001";
    // `from` / `to` are column headers; "(none)" is the untagged column.
    function move(raw: string, from: string, to: string, peer = to === "(none)" ? "Peer" : `Peer #${to}`) {
      loadSavedTagBoard({ move: raw, peer });
      const { root, dispose } = mount(() => <Block id="board" />);
      const columns = [...root.querySelectorAll(".sheet-board-column:not(.sheet-board-add-tag-column) .sheet-board-header span:first-child")]
        .map((header) => header.textContent);
      const source = columns.indexOf(from), target = columns.indexOf(to);
      expect(Math.abs(target - source)).toBe(1);
      const card = root.querySelector<HTMLElement>(`[data-board-col="${source}"] [data-block-id="move"]`)!;
      card.click();
      const selected = cellSel();
      if (how === "key") {
        expect(handleCellSelectionKey(keydown(target > source ? "ArrowRight" : "ArrowLeft", { ctrlKey: true }))).toBe(true);
      } else {
        const previous = document.elementFromPoint;
        const column = root.querySelector<HTMLElement>(`[data-board-col="${target}"]`)!;
        document.elementFromPoint = () => column;
        card.dispatchEvent(pointer("pointerdown", 0, 0));
        window.dispatchEvent(pointer("pointermove", 12, 0));
        window.dispatchEvent(pointer("pointerup", 12, 0));
        document.elementFromPoint = previous;
      }
      return { root, dispose, source, selected };
    }

    it.each([
      ["a property", "owner:: Alice", "(none)", "work"],
      ["a property above the tag", "owner:: Alice\n#old", "old", "new"],
      ["a date line", "SCHEDULED: <2026-12-24 Thu>", "(none)", "work"],
      ["a CLOSED date line", "CLOSED: [2026-12-24 Thu]\n#old", "old", "new"],
      ["two dates", "SCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu>", "(none)", "work"],
      ["a closed and a scheduled date", "CLOSED: [2026-12-24 Thu] SCHEDULED: <2026-12-24 Thu>", "(none)", "work"],
      ["a drawer", ":LOGBOOK:\nCLOCK: [2026-12-24 Thu 10:00:00]\n:END:", "(none)", "work"],
      ["an empty line", "\nCall Bob", "(none)", "work"],
      ["an empty line above the tag", "\n#old", "old", "(none)"],
      ["a tag before what reads as an id", `#old id:: ${uuid}`, "old", "(none)"],
      ["a tag before what reads as a property", "#old owner:: Alice", "old", "new"],
      ["a tag before what reads as a task", "#old TODO call", "old", "(none)"],
      ["a tag before what reads as a date", "#old SCHEDULED: <2026-12-24 Thu>", "old", "new"],
      ["a tag before what reads as a rule", "#old ---", "old", "(none)"],
      ["a tag before a code fence", "#old ```\nx\n```", "old", "(none)"],
      ["a code fence", "```js\nx\n```", "(none)", "work"],
      ["a table", "| a | b |\n|---|---|\n| 1 | 2 |", "(none)", "work"],
      ["a rule", "---", "(none)", "work"],
    ])("writes nothing and says so when the card starts with %s", (_, raw, from, to) => {
      const { root, dispose, source, selected } = move(raw, from, to);
      expect(doc.byId.move.raw).toBe(raw);
      expect(toasts().map((toast) => toast.text)).toEqual([msg("sheet-tag-move-refused")]);
      expect(root.querySelector(`[data-board-col="${source}"] [data-block-id="move"]`)).not.toBeNull();
      expect(cellSel()).toEqual(selected);
      dispose();
    });

    it.each([
      ["Call #old Bob", "old", "new", "Call Bob #new"],
      ["TODO [#A] Call #old, then\nowner:: Alice", "old", "new", "TODO [#A] Call, then #new\nowner:: Alice"],
      ["#old\nCall Bob", "old", "new", "#new\nCall Bob"],
      ["#old\nCall Bob", "old", "(none)", "\nCall Bob"],
      ["SCHEDULED: <2026-12-24 Thu> Call #old", "old", "new", "SCHEDULED: <2026-12-24 Thu> Call #new"],
      ["Call Bob", "(none)", "work", "Call Bob #work"],
      ["Cost \\$5", "(none)", "work", "Cost \\$5 #work"],
      ["Call #old\na\\*b", "old", "new", "Call #new\na\\*b"],
      ["Call #old\nsee a\\*b and \\#x", "old", "(none)", "Call\nsee a\\*b and \\#x"],
      ["SCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu> Call #old", "old", "new", "SCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu> Call #new"],
    ])("writes %j moved from %s to %s as before", (raw, from, to, expected) => {
      const { dispose } = move(raw, from, to);
      expect(doc.byId.move.raw).toBe(expected);
      expect(toasts()).toEqual([]);
      dispose();
    });

    it("moves between two columns that differ in capitals under the same rule", () => {
      move("Call #old", "old", "Old").dispose();
      expect(doc.byId.move.raw).toBe("Call #Old");
      document.body.innerHTML = "";
      move("owner:: Alice\n#old\nBody", "old", "Old").dispose();
      expect(doc.byId.move.raw).toBe("owner:: Alice\n#old\nBody");
      expect(toasts()).toHaveLength(1);
    });

    it("says so and writes nothing when the tag is only below the title", () => {
      const { dispose } = move("Title\nbody #old", "old", "new");
      expect(doc.byId.move.raw).toBe("Title\nbody #old");
      expect(toasts()).toHaveLength(1);
      dispose();
    });
  });

  it("Ctrl+Arrow on a tag board rewrites the raw tag token", () => {
    loadTagBoard({
      keep: "Keep #alpha",
      move: "Read #alpha",
      beta: "Other #beta",
    });
    const { dispose } = mount(() => <Block id="board" />);

    setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 0 });
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);

    expect(doc.byId.move.raw).toBe("Read #beta");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 1 });

    dispose();
  });

  it("keeps a multi-tag card bound to the selected tag column for keyboard moves", () => {
    loadTagBoard({ todo: "Card #alpha #beta", other: "Other #gamma" });
    const { root, dispose } = mount(() => <Block id="board" />);
    const betaColumn = [...root.querySelectorAll<HTMLElement>(".sheet-board-column")].find(
      (column) => column.querySelector(".sheet-board-header span")?.textContent === "beta"
    )!;
    const betaCard = betaColumn.querySelector<HTMLElement>('[data-block-id="todo"]')!;

    betaCard.click();
    const selected = cellSel();
    expect(selected?.kind === "cell" ? { col: selected.col, rowId: selected.rowId, columnId: selected.columnId } : null)
      .toEqual({ col: 1, rowId: "todo", columnId: JSON.stringify("beta") });

    const otherBefore = doc.byId.other.raw;
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(doc.byId.todo.raw).toContain("#alpha");
    expect(doc.byId.todo.raw).not.toContain("#beta");
    expect(doc.byId.todo.raw).toContain("#gamma");
    expect(doc.byId.other.raw).toBe(otherBefore);
    dispose();
  });

  it("keeps Board editor ownership stable across numeric column reorder but not membership change", () => {
    const beta = { gridId: "board", surfaceId: "main", rowId: "todo", columnId: JSON.stringify("beta"), row: 0, col: 1 };
    expect(cellOwner(beta)).toBe(cellOwner({ ...beta, col: 4 }));
    expect(cellOwner(beta)).not.toBe(cellOwner({ ...beta, columnId: JSON.stringify("gamma"), col: 1 }));
  });

  it("dragging a tag card between columns removes the source tag and appends the target tag", () => {
    loadTagBoard({
      move: "Read #alpha",
      beta: "Other #beta",
    });
    const { root, dispose } = mount(() => <Block id="board" />);
    const card = root.querySelector('[data-block-id="move"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;

    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));
    window.dispatchEvent(pointer("pointerup", 12, 0));

    expect(doc.byId.move.raw).toBe("Read #beta");

    document.elementFromPoint = prevElementFromPoint;
    dispose();
  });

  it("adds a session-only tag column and persists it when a card is moved there", async () => {
    loadTagBoard({
      move: "Read #alpha",
    });
    const { root, dispose } = mount(() => <Block id="board" />);

    (root.querySelector(".sheet-board-add-tag-ghost") as HTMLButtonElement).click();
    let input = root.querySelector(".sheet-board-add-tag-input") as HTMLInputElement;
    input.value = "bad tag";
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    expect(root.querySelectorAll(".sheet-board-header")).toHaveLength(1);
    expect(input.classList.contains("sheet-input-invalid")).toBe(true);

    input.value = "gamma";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await tick();

    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual([
      "alpha1",
      "gamma0",
    ]);

    const card = root.querySelector('[data-block-id="move"]') as HTMLElement;
    const target = root.querySelector('[data-board-col="1"]') as HTMLElement;
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;
    card.dispatchEvent(pointer("pointerdown", 0, 0));
    window.dispatchEvent(pointer("pointermove", 12, 0));
    window.dispatchEvent(pointer("pointerup", 12, 0));
    document.elementFromPoint = prevElementFromPoint;
    await tick();

    expect(doc.byId.move.raw).toBe("Read #gamma");
    expect([...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim())).toEqual(["gamma1"]);

    dispose();
  });

  it("toasts once when a query-board move leaves the refreshed query rows", async () => {
    loadBoardDoc();
    let setGroups!: (groups: RefGroup[]) => void;
    const Harness = () => {
      const [groups, writeGroups] = createSignal<RefGroup[]>(queryGroups(["todo"]));
      setGroups = writeGroups;
      return <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups()} />;
    };
    const { dispose } = mount(() => <Harness />);

    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0 });
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(toasts()).toHaveLength(0);

    setGroups(queryGroups([]));
    await tick();

    expect(toasts().map((t) => [t.message, t.kind])).toEqual([
      ["Moved out of this query's results", "info"],
    ]);

    setGroups(queryGroups([]));
    await tick();
    expect(toasts()).toHaveLength(1);

    dispose();
  });

  it.each(["drag", "keyboard"] as const)("a query-board %s writes a card whose drawer closer has text after it", async (gesture) => {
    const raw = "Row\n:PROPERTIES:\n:kept: original\n:END: trailing";
    loadBoardDoc(raw);
    setDoc({ pages: [{ ...page(["board"]), format: "org" }] });
    setDoc("byId", "doing", "raw", "Other\n:PROPERTIES:\n:day: Friday\n:END:");
    let refresh!: () => void;
    const Harness = () => {
      const [groups, setGroups] = createSignal(queryGroups(["todo", "doing"]));
      refresh = () => setGroups(queryGroups(["doing"]));
      return <SheetBoard ownerId="board" rowSource="query" groupBy="prop:day" groups={groups()} />;
    };
    const { root, dispose } = mount(() => <Harness />);
    try {
      const card = root.querySelector<HTMLElement>('[data-block-id="todo"]')!;
      const source = card.closest<HTMLElement>("[data-board-col]")!;
      const target = root.querySelector('[data-block-id="doing"]')!.closest<HTMLElement>("[data-board-col]")!;
      expect(source.dataset.boardCol).not.toBe(target.dataset.boardCol);
      if (gesture === "drag") {
        const elementFromPoint = document.elementFromPoint;
        document.elementFromPoint = () => target;
        try {
          card.dispatchEvent(pointer("pointerdown", 0, 0));
          window.dispatchEvent(pointer("pointermove", 12, 0));
          window.dispatchEvent(pointer("pointerup", 12, 0));
        } finally { document.elementFromPoint = elementFromPoint; }
      } else {
        const col = Number(source.dataset.boardCol);
        setCellSel({ gridId: "board", surfaceId: "main", row: 0, col });
        const key = Number(target.dataset.boardCol) < col ? "ArrowLeft" : "ArrowRight";
        expect(handleCellSelectionKey(keydown(key, { ctrlKey: true }))).toBe(true);
      }
      expect(doc.byId.todo.raw).toBe("Row\n:PROPERTIES:\n:kept: original\n:day: Friday\n:END: trailing");
      refresh();
      await tick();
      expect(toasts().map((toast) => toast.message)).toEqual(["Moved out of this query's results"]);
    } finally { dispose(); }
  });

  it.each(["drag", "keyboard"] as const)("a refused query-board %s does not report a move after refresh", async (gesture) => {
    // The writer adds no row under a key holding `@`; only the row that has it reads it.
    const raw = "Row\n:PROPERTIES:\n:kept: original\n:END:";
    loadBoardDoc(raw);
    setDoc({ pages: [{ ...page(["board"]), format: "org" }] });
    setDoc("byId", "doing", "raw", "Other\n:PROPERTIES:\n:a@b: Friday\n:END:");
    let refresh!: () => void;
    const Harness = () => {
      const [groups, setGroups] = createSignal(queryGroups(["todo", "doing"]));
      refresh = () => setGroups(queryGroups(["doing"]));
      return <SheetBoard ownerId="board" rowSource="query" groupBy="prop:a@b" groups={groups()} />;
    };
    const { root, dispose } = mount(() => <Harness />);
    try {
      const card = root.querySelector<HTMLElement>('[data-block-id="todo"]')!;
      const source = card.closest<HTMLElement>("[data-board-col]")!;
      const target = root.querySelector('[data-block-id="doing"]')!.closest<HTMLElement>("[data-board-col]")!;
      expect(source.dataset.boardCol).not.toBe(target.dataset.boardCol);
      if (gesture === "drag") {
        const elementFromPoint = document.elementFromPoint;
        document.elementFromPoint = () => target;
        try {
          card.dispatchEvent(pointer("pointerdown", 0, 0));
          window.dispatchEvent(pointer("pointermove", 12, 0));
          window.dispatchEvent(pointer("pointerup", 12, 0));
        } finally { document.elementFromPoint = elementFromPoint; }
      } else {
        const col = Number(source.dataset.boardCol);
        setCellSel({ gridId: "board", surfaceId: "main", row: 0, col });
        const key = Number(target.dataset.boardCol) < col ? "ArrowLeft" : "ArrowRight";
        expect(handleCellSelectionKey(keydown(key, { ctrlKey: true }))).toBe(true);
      }
      expect(doc.byId.todo.raw).toBe(raw);
      expect(saveFixture.markDirty).not.toHaveBeenCalled();
      const refused = toasts().map((toast) => [toast.message, toast.kind]);
      expect(refused.map(([, kind]) => kind)).toEqual(["error"]);
      refresh();
      await tick();
      expect(toasts().map((toast) => [toast.message, toast.kind])).toEqual(refused);
    } finally { dispose(); }
  });

  it("does not toast when a query-board move remains in refreshed query rows", async () => {
    loadBoardDoc();
    let setGroups!: (groups: RefGroup[]) => void;
    const Harness = () => {
      const [groups, writeGroups] = createSignal<RefGroup[]>(queryGroups(["todo"]));
      setGroups = writeGroups;
      return <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups()} />;
    };
    const { dispose } = mount(() => <Harness />);

    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0 });
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);

    setGroups(queryGroups(["todo"]));
    await tick();

    expect(toasts()).toHaveLength(0);

    dispose();
  });

  it("refuses to move a multi-tag card into none", () => {
    loadTagBoard({
      multi: "Read #alpha #beta",
      empty: "No tags",
    });
    const { dispose } = mount(() => <Block id="board" />);

    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1 });
    expect(handleCellSelectionKey(keydown("ArrowRight", { ctrlKey: true }))).toBe(true);
    expect(doc.byId.multi.raw).toBe("Read #alpha #beta");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 1 });

    dispose();
  });

  it("selects only one coordinate for a duplicated tag card", () => {
    loadTagBoard({ multi: "Read #alpha #beta" });
    const { root, dispose } = mount(() => <Block id="board" />);

    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1 });

    const cards = [...root.querySelectorAll('[data-block-id="multi"]')] as HTMLElement[];
    expect(cards).toHaveLength(2);
    expect(cards.map((card) => card.classList.contains("sheet-cell-selected"))).toEqual([false, true]);

    dispose();
  });

  it("renders a query board exactly once when the query block has board view props", async () => {
    setDoc({
      byId: {
        query: node("query", "{{query (todo TODO)}}\ntine.view:: board\ntine.group-by:: state", null),
        todo: node("todo", "TODO From query", null),
      },
      pages: [page(["query", "todo"])],
      feed: ["Sheet"],
      loaded: true,
    });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(queryGroups(["todo"])) }); // master: the engine run

    const { root, dispose } = mount(() => <Block id="query" />);
    await tick();
    await tick();

    expect(root.querySelectorAll(".sheet-board")).toHaveLength(1);
    expect(root.querySelector(".block-sheet-container > .sheet-scroll > .sheet-board-wrap > .sheet-board")).not.toBeNull();
    expect(document.body.textContent).toContain("From query");

    dispose();
  });

  it("renders exactly one board when the query macro shares its block with a heading (Martin's ghost board)", async () => {
    // The §4 demo regression: heading + {{query}} + view props in ONE block, no
    // children. detectMacro (exact-body) misses this shape, so the
    // children-source face used to render a second, empty workflow board.
    setDoc({
      byId: {
        query: node(
          "query",
          "## 4 · Task kanban\n{{query (todo TODO)}}\ntine.view:: board\ntine.group-by:: state",
          null
        ),
        todo: node("todo", "TODO From query", null),
      },
      pages: [page(["query", "todo"])],
      feed: ["Sheet"],
      loaded: true,
    });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(queryGroups(["todo"])) }); // master: the engine run

    const { root, dispose } = mount(() => <Block id="query" />);
    await tick();
    await tick();

    expect(root.querySelectorAll(".sheet-board")).toHaveLength(1);
    expect(document.body.textContent).toContain("From query");

    dispose();
  });

  it("renders exactly one board when text and a query macro share the same line", async () => {
    setDoc({
      byId: {
        query: node(
          "query",
          "Current work {{query (todo TODO)}}\ntine.view:: board\ntine.group-by:: state",
          null
        ),
        todo: node("todo", "TODO From inline query", null),
      },
      pages: [page(["query", "todo"])],
      feed: ["Sheet"],
      loaded: true,
    });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(queryGroups(["todo"])) }); // master: the engine run

    const { root, dispose } = mount(() => <Block id="query" />);
    await tick();
    await tick();

    expect(root.querySelectorAll(".sheet-board")).toHaveLength(1);
    expect(document.body.textContent).toContain("From inline query");

    dispose();
  });

  describe("ragged board-cell keyboard state model (Markdown and Org)", () => {
    type BoardFormat = "md" | "org";

    function mountRaggedBoard(format: BoardFormat, cards: [string, string][], expectedHeaders: string[]) {
      const boardRaw = format === "org"
        ? "Board\n:PROPERTIES:\n:tine.view: board\n:tine.group-by: state\n:END:"
        : "Board\ntine.view:: board\ntine.group-by:: state";
      const byId: Record<string, StoreNode> = {
        above: node("above", "Above", null),
        board: node("board", boardRaw, null, cards.map(([id]) => id)),
        below: node("below", "Below", null),
      };
      for (const [id, raw] of cards) byId[id] = node(id, raw, "board");
      setDoc({
        byId,
        pages: [{ ...page(["above", "board", "below"]), format }],
        feed: ["Sheet"],
        loaded: true,
      });
      const mounted = mount(() => <><Block id="above" /><Block id="board" /><Block id="below" /></>);
      const headers = [...mounted.root.querySelectorAll(".sheet-board-header")].map((el) => el.textContent);
      expect(headers).toEqual(expectedHeaders);
      return mounted;
    }

    function clickCard(root: ParentNode, id: string) {
      root.querySelector<HTMLElement>(`[data-block-id="${id}"]`)!.click();
    }

    function pressKey(key: string, init: Partial<KeyboardEvent> = {}) {
      const code = init.code ?? (key === " " ? "Space" : key === "Tab" ? "Tab" : key.startsWith("Arrow") ? key : "");
      expect(handleCellSelectionKey(new KeyboardEvent("keydown", {
        key, code, bubbles: true, cancelable: true,
        ctrlKey: init.ctrlKey ?? false, metaKey: init.metaKey ?? false,
        shiftKey: init.shiftKey ?? false, altKey: init.altKey ?? false,
      }))).toBe(true);
    }

    const boardACards: [string, string][] = [
      ["t1", "TODO t1"], ["t2", "TODO t2"], ["t3", "TODO t3"],
      ["d1", "DOING d1"], ["n1", "n1"], ["n2", "n2"],
    ];
    const boardBCards: [string, string][] = [
      ["a1", "TODO a1"], ["a2", "TODO a2"], ["b1", "DOING b1"],
    ];
    const boardCCards: [string, string][] = [
      ["s3", "DONE s3"], ["s1", "s1"], ["s2", "s2"],
    ];

    it.each(["md", "org"] as const)("C6 sequences clamp to column heights and skip empty slots (%s)", (format) => {
      const { root, dispose } = mountRaggedBoard(format, boardACards, ["TODO3", "DOING1", "DONE0", "(none)2"]);
      try {
        // short-down
        clickCard(root, "d1");
        pressKey("ArrowDown");
        expect(cellSel()).toBeNull();
        expect(topSelected()).toEqual(["below"]);

        // tall-right
        clickCard(root, "t3");
        pressKey("ArrowRight");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "d1" });
        pressKey("ArrowRight");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 3, rowId: "n1" });
        pressKey("ArrowRight");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 3, rowId: "n1" });

        // none-left
        clickCard(root, "n2");
        pressKey("ArrowLeft");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "d1" });
        pressKey("ArrowLeft");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 0, rowId: "t1" });
        pressKey("ArrowLeft");
        expect(cellSel()).toBeNull();
        expect(topSelected()).toEqual(["board"]);

        // tab-walk (row-major skipping ghosts)
        clickCard(root, "t1");
        const tabIds: (string | undefined)[] = [];
        for (let i = 0; i < 7; i++) {
          pressKey("Tab");
          const s = cellSel();
          tabIds.push(s?.kind === "cell" ? s.rowId : undefined);
        }
        expect(tabIds).toEqual(["d1", "n1", "t2", "n2", "t3", "t3", "t3"]);

        // shift-tab-walk (reverse row-major skipping ghosts)
        clickCard(root, "n2");
        const shiftTabIds: (string | undefined)[] = [];
        for (let i = 0; i < 6; i++) {
          pressKey("Tab", { shiftKey: true });
          const s = cellSel();
          shiftTabIds.push(s?.kind === "cell" ? s.rowId : undefined);
        }
        expect(shiftTabIds).toEqual(["t2", "n1", "d1", "t1", "t1", "t1"]);
      } finally {
        dispose();
      }
    });

    it.each(["md", "org"] as const)("C7 ranges, Enter, and Ctrl+Right into empty column (%s)", (format) => {
      const { root, dispose } = mountRaggedBoard(format, boardACards, ["TODO3", "DOING1", "DONE0", "(none)2"]);
      try {
        // Ctrl+A spans H x cols rectangle
        clickCard(root, "t1");
        pressKey("a", { ctrlKey: true });
        expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 0, col: 0 }, focus: { row: 2, col: 3 } });

        // Shift+Space and Ctrl+Space keep rectangular range
        clickCard(root, "n2");
        pressKey(" ", { code: "Space", shiftKey: true });
        expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 1, col: 0 }, focus: { row: 1, col: 3 } });
        clickCard(root, "d1");
        pressKey(" ", { code: "Space", ctrlKey: true });
        expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 0, col: 1 }, focus: { row: 2, col: 1 } });

        // Enter on ghost focus does not edit or write
        const rawsBeforeGhost = Object.fromEntries(Object.entries(doc.byId).map(([k, v]) => [k, v.raw]));
        clickCard(root, "t3");
        pressKey("ArrowRight", { shiftKey: true });
        pressKey("Enter");
        expect(editingId()).toBeNull();
        expect(Object.fromEntries(Object.entries(doc.byId).map(([k, v]) => [k, v.raw]))).toEqual(rawsBeforeGhost);

        // Ctrl+Right on ghost focus clears selection and writes nothing
        pressKey("ArrowRight", { ctrlKey: true });
        expect(cellSel()).toBeNull();
        expect(Object.fromEntries(Object.entries(doc.byId).map(([k, v]) => [k, v.raw]))).toEqual(rawsBeforeGhost);

        // Enter on real card starts editing that card
        clickCard(root, "d1");
        pressKey("Enter");
        expect(editingId()).toBe("d1");
        endEdit("blur");

        // Ctrl+Right on real card moves into empty DONE column and writes only that card
        const otherBefore = { t1: doc.byId.t1.raw, t2: doc.byId.t2.raw, t3: doc.byId.t3.raw, n1: doc.byId.n1.raw, n2: doc.byId.n2.raw };
        clickCard(root, "d1");
        pressKey("ArrowRight", { ctrlKey: true });
        expect(doc.byId.d1.raw).toContain("DONE d1");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 2, rowId: "d1" });
        expect({ t1: doc.byId.t1.raw, t2: doc.byId.t2.raw, t3: doc.byId.t3.raw, n1: doc.byId.n1.raw, n2: doc.byId.n2.raw }).toEqual(otherBefore);
      } finally {
        endEdit("blur");
        dispose();
      }
    });

    it.each(["md", "org"] as const)("review acceptance matrix R1-1..R1-4, R2-1..R2-16, and G-1..G-2 (%s)", (format) => {
      // Board A cases: R1-1..R1-4, R2-1, R2-4, R2-6..R2-9, R2-11..R2-13
      {
        const { root, dispose } = mountRaggedBoard(format, boardACards, ["TODO3", "DOING1", "DONE0", "(none)2"]);
        try {
          const rangeFrom = (card: string, sr: number) => {
            clickCard(root, card);
            for (let i = 0; i < sr; i++) pressKey("ArrowRight", { shiftKey: true });
          };
          // R1-1: t3+SRx2 (2,2) Up -> d1 (0,1)
          rangeFrom("t3", 2); pressKey("ArrowUp");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "d1" });
          // R1-2: t3+SR (2,1) Up -> d1 (0,1)
          rangeFrom("t3", 1); pressKey("ArrowUp");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "d1" });
          // R1-3: t3+SRx2 (2,2) Left -> d1 (0,1)
          rangeFrom("t3", 2); pressKey("ArrowLeft");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "d1" });
          // R1-4: t3+SRx2 (2,2) Right -> n2 (1,3)
          rangeFrom("t3", 2); pressKey("ArrowRight");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 1, col: 3, rowId: "n2" });
          // R2-1: t2+SR (1,1) Up -> d1 (0,1)
          rangeFrom("t2", 1); pressKey("ArrowUp");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "d1" });
          // R2-4: t2+SR (1,1) Down -> exit below
          rangeFrom("t2", 1); pressKey("ArrowDown");
          expect(cellSel()).toBeNull(); expect(topSelected()).toEqual(["below"]);
          // R2-6: t3+SR (2,1) Left -> t3 (2,0)
          rangeFrom("t3", 1); pressKey("ArrowLeft");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 2, col: 0, rowId: "t3" });
          // R2-7: t2+SR (1,1) Left -> t2 (1,0)
          rangeFrom("t2", 1); pressKey("ArrowLeft");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 1, col: 0, rowId: "t2" });
          // R2-8: t3+SR (2,1) Right -> n2 (1,3)
          rangeFrom("t3", 1); pressKey("ArrowRight");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 1, col: 3, rowId: "n2" });
          // R2-9: Ctrl+A (2,3) Up -> n2 (1,3)
          clickCard(root, "t1"); pressKey("a", { ctrlKey: true }); pressKey("ArrowUp");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 1, col: 3, rowId: "n2" });
          // R2-11: t2+SR (1,1) Shift+Tab -> t2 (1,0)
          rangeFrom("t2", 1); pressKey("Tab", { shiftKey: true });
          expect(cellSel()).toMatchObject({ kind: "cell", row: 1, col: 0, rowId: "t2" });
          // R2-12: Ctrl+A (2,3) Right -> keeps range
          clickCard(root, "t1"); pressKey("a", { ctrlKey: true }); pressKey("ArrowRight");
          expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 0, col: 0 }, focus: { row: 2, col: 3 } });
          // R2-13: t1+SRx3 (0,3) Right -> keeps range
          rangeFrom("t1", 3); pressKey("ArrowRight");
          expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 3 } });
        } finally {
          dispose();
        }
      }

      // Board B cases: R2-2, R2-3, R2-5, R2-10, R2-14..R2-16
      {
        const { root, dispose } = mountRaggedBoard(format, boardBCards, ["TODO2", "DOING1", "DONE0"]);
        try {
          const rangeFrom = (card: string, sr: number) => {
            clickCard(root, card);
            for (let i = 0; i < sr; i++) pressKey("ArrowRight", { shiftKey: true });
          };
          // R2-2: a2+SR (1,1) Up -> b1 (0,1)
          rangeFrom("a2", 1); pressKey("ArrowUp");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "b1" });
          // R2-3: a2+SRx2 (1,2) Up -> b1 (0,1)
          rangeFrom("a2", 2); pressKey("ArrowUp");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "b1" });
          // R2-5: a1+SRx2 (0,2) Down -> exit below
          rangeFrom("a1", 2); pressKey("ArrowDown");
          expect(cellSel()).toBeNull(); expect(topSelected()).toEqual(["below"]);
          // R2-10: a1+SRx2 (0,2) Left -> b1 (0,1)
          rangeFrom("a1", 2); pressKey("ArrowLeft");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "b1" });
          // R2-14: a1+SR (0,1) Right -> keeps range
          rangeFrom("a1", 1); pressKey("ArrowRight");
          expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } });
          // R2-15: a1+SRx2 (0,2) Right -> keeps range
          rangeFrom("a1", 2); pressKey("ArrowRight");
          expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 2 } });
          // R2-16: a1+SRx2 (0,2) Up -> exit above
          rangeFrom("a1", 2); pressKey("ArrowUp");
          expect(cellSel()).toBeNull(); expect(topSelected()).toEqual(["above"]);
        } finally {
          dispose();
        }
      }

      // Board C cases: G-1, G-2 (ghost-anchor collapse)
      {
        const { root, dispose } = mountRaggedBoard(format, boardCCards, ["TODO0", "DOING0", "DONE1", "(none)2"]);
        try {
          // G-1: Ctrl+A anchor (0,0) ghost -> Escape lands on s3 (0,2)
          clickCard(root, "s3"); pressKey("a", { ctrlKey: true }); pressKey("Escape");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 2, rowId: "s3" });
          // G-2: Shift+Space row 1 -> Shift+Left x3 collapses ghost anchor (1,0) onto s3 (0,2)
          clickCard(root, "s2"); pressKey(" ", { code: "Space", shiftKey: true });
          pressKey("ArrowLeft", { shiftKey: true });
          pressKey("ArrowLeft", { shiftKey: true });
          pressKey("ArrowLeft", { shiftKey: true });
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 2, rowId: "s3" });
        } finally {
          dispose();
        }
      }
    });

    it("C8 paginated query board clamps to displayed column heights before and after Load More", () => {
      const fillerNodes: Record<string, StoreNode> = {};
      const fillerBlocks = Array.from({ length: 230 }, (_, i) => {
        const id = `f${i}`;
        const raw = `TODO Filler ${i}`;
        fillerNodes[id] = { id, raw, collapsed: false, parent: null, page: "Remote", children: [], ...blockNow() };
        return { id, raw, marker: "TODO", collapsed: false, children: [] };
      });
      const doingBlocks = Array.from({ length: 3 }, (_, i) => {
        const id = `g${i}`;
        const raw = `DOING G ${i}`;
        fillerNodes[id] = { id, raw, collapsed: false, parent: null, page: "Remote", children: [], ...blockNow() };
        return { id, raw, marker: "DOING", collapsed: false, children: [] };
      });
      const remote: FeedPage = {
        name: "Remote", kind: "page", title: "Remote", preBlock: null,
        roots: [...fillerBlocks.map((b) => b.id), ...doingBlocks.map((b) => b.id)],
        format: "md", readOnly: false, guide: false, ...pageNow(),
      };
      setDoc({
        byId: {
          above: node("above", "Above", null),
          board: node("board", "Board\ntine.view:: board\ntine.group-by:: state", null),
          below: node("below", "Below", null),
          ...fillerNodes,
        },
        pages: [page(["above", "board", "below"]), remote],
        feed: ["Sheet"],
        loaded: true,
      });
      const groups: RefGroup[] = [{ page: "Remote", kind: "page", blocks: [...fillerBlocks, ...doingBlocks], ...readNow() }];
      const { root, dispose } = mount(() => <SheetBoard ownerId="board" rowSource="query" groupBy="state" groups={groups} />);
      try {
        expect([...root.querySelectorAll(".sheet-board-header")].map((el) => el.textContent))
          .toEqual(["TODO200", "DOING0", "DONE0"]);

        // Pre-load: Right from f150 keeps f150 (shown neighbours empty); Left then exits to board
        clickCard(root, "f150");
        pressKey("ArrowRight");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 150, col: 0, rowId: "page\0Remote\0f150" });
        pressKey("ArrowLeft");
        expect(cellSel()).toBeNull();
        expect(topSelected()).toEqual(["board"]);

        // Load More reveals remaining 30 TODO + 3 DOING
        root.querySelector<HTMLButtonElement>(".sheet-load-more")!.click();
        expect([...root.querySelectorAll(".sheet-board-header")].map((el) => el.textContent))
          .toEqual(["TODO230", "DOING3", "DONE0"]);

        // Post-load: f229 Right clamps to g2 (2,1), Ctrl+Right moves only g2 to DONE
        clickCard(root, "f229");
        pressKey("ArrowRight");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 2, col: 1, rowId: "page\0Remote\0g2" });
        pressKey("ArrowRight", { ctrlKey: true });
        expect(doc.byId.g2.raw).toBe("DONE G 2");
        expect(doc.byId.f229.raw).toBe("TODO Filler 229");
        expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 2, rowId: "page\0Remote\0g2" });

        // Post-load: Down at bottom of shorter DOING column leaves the board
        clickCard(root, "g1");
        pressKey("ArrowDown");
        expect(cellSel()).toBeNull();
        expect(topSelected()).toEqual(["below"]);
      } finally {
        dispose();
      }
    });

    it.each(["md", "org"] as const)("Escape from a range after board changes follows anchorRowId and clamps ghost anchors (%s)", (format) => {
      // 1. Card above anchor removed from anchor column: Escape lands on anchor card t2 at (0,0), not slot (1,0) t3.
      {
        const { root, dispose } = mountRaggedBoard(format, boardACards, ["TODO3", "DOING1", "DONE0", "(none)2"]);
        try {
          clickCard(root, "t2");
          pressKey("ArrowRight", { shiftKey: true });
          expect(cellSel()).toMatchObject({ kind: "range", anchor: { row: 1, col: 0 }, focus: { row: 1, col: 1 } });
          setRaw("t1", "DOING t1");
          pressKey("Escape");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 0, rowId: "t2" });
        } finally {
          dispose();
        }
      }

      // 2. Anchor card moved to another column: Escape follows anchor card t2 to DOING (0,1).
      {
        const { root, dispose } = mountRaggedBoard(format, boardACards, ["TODO3", "DOING1", "DONE0", "(none)2"]);
        try {
          clickCard(root, "t2");
          pressKey("ArrowRight", { shiftKey: true });
          setRaw("t2", "DOING t2");
          pressKey("Escape");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "t2", columnId: JSON.stringify("DOING") });
        } finally {
          dispose();
        }
      }

      // 3. Anchor card deleted: Escape clears selection rather than landing on the card now at slot (1,0).
      {
        const { root, dispose } = mountRaggedBoard(format, boardACards, ["TODO3", "DOING1", "DONE0", "(none)2"]);
        try {
          clickCard(root, "t2");
          pressKey("ArrowRight", { shiftKey: true });
          setDoc("byId", "board", "children", (ids) => ids.filter((id) => id !== "t2"));
          setDoc("byId", "t2", undefined!);
          pressKey("Escape");
          expect(cellSel()).toBeNull();
        } finally {
          dispose();
        }
      }

      // 4. Ghost anchor (no anchorRowId): Escape resolves through clampCell to a real card.
      {
        const { root, dispose } = mountRaggedBoard(format, boardCCards, ["TODO0", "DOING0", "DONE1", "(none)2"]);
        try {
          clickCard(root, "s3");
          pressKey("a", { ctrlKey: true });
          setRaw("s1", "DOING s1");
          pressKey("Escape");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "s1" });
        } finally {
          dispose();
        }
      }

      // 5. Tags-grouped board: Escape from a range anchored on a card's second-tag column stays in that column.
      {
        const boardRaw = format === "org"
          ? "Board\n:PROPERTIES:\n:tine.view: board\n:tine.group-by: tags\n:END:"
          : "Board\ntine.view:: board\ntine.group-by:: tags";
        setDoc({
          byId: {
            board: node("board", boardRaw, null, ["c1", "c2", "c3"]),
            c1: node("c1", "Shared #alpha #beta", "board"),
            c2: node("c2", "Alpha only #alpha", "board"),
            c3: node("c3", "Alpha two #alpha", "board"),
          },
          pages: [{ ...page(["board"]), format }],
          feed: ["Sheet"],
          loaded: true,
        });
        const { root, dispose } = mount(() => <Block id="board" />);
        try {
          const betaCard = root.querySelector<HTMLElement>('[data-board-col="1"] [data-block-id="c1"]')!;
          betaCard.click();
          pressKey("ArrowDown", { shiftKey: true });
          setRaw("c2", "Now beta #alpha #beta");
          pressKey("Escape");
          expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 1, rowId: "c1", columnId: JSON.stringify("beta") });
        } finally {
          dispose();
        }
      }
    });
  });
});

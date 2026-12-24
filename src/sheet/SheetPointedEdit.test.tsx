// An edit in a sheet or on a board changes what the user pointed at, and nothing else.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { resetStore, undo } from "../document";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { projectPage } from "../document/convert";
import { installKeybindings } from "../actions/keybindings";
import { resetCellSelectionForTests } from "./selection";

const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? () => {} : saveFixture.actual?.[key as string],
  has: () => true,
}));

beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await initParser();
});

const cleanups: (() => void)[] = [];
afterEach(() => {
  while (cleanups.length) cleanups.pop()!();
  vi.restoreAllMocks();
  resetCellSelectionForTests();
  resetStore();
  document.body.innerHTML = "";
});

function load(host: string, rows: Record<string, string>) {
  const page: FeedPage = { name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["host"], format: "md", readOnly: false, guide: false };
  const node = (id: string, raw: string, parent: string | null, children: string[] = []): StoreNode =>
    ({ id, raw, collapsed: false, parent, page: "Sheet", children });
  const ids = Object.keys(rows);
  setDoc({
    byId: { host: node("host", host, null, ids), ...Object.fromEntries(ids.map((id) => [id, node(id, rows[id], "host")])) },
    pages: [page], feed: ["Sheet"], loaded: true,
  });
}

function mount(view: () => JSX.Element): HTMLElement {
  const root = document.createElement("div");
  document.body.appendChild(root);
  cleanups.push(render(view, root), installKeybindings());
  return root;
}

function pointer(type: string, x: number): Event {
  return Object.defineProperty(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: 0 }), "pointerId", { value: 1 });
}

function drag(root: HTMLElement, id: string, column: string | null) {
  const target = [...root.querySelectorAll<HTMLElement>(".sheet-board-column")]
    .find((el) => column === null ? el.querySelector('[data-block-id="plain"]') : el.querySelector(`[data-block-id="in-${column}"]`))!;
  const before = document.elementFromPoint;
  document.elementFromPoint = () => target;
  try {
    root.querySelector(`.sheet-board-card[data-block-id="${id}"]`)!.dispatchEvent(pointer("pointerdown", 0));
    window.dispatchEvent(pointer("pointermove", 30));
    window.dispatchEvent(pointer("pointerup", 30));
  } finally { document.elementFromPoint = before; }
}

describe("a card dragged between the columns of a tags board", () => {
  const LOG = ":LOGBOOK:\nCLOCK: [2026-12-24 Thu 10:00:00]\n:END:";
  it.each([
    ["owner:: Alice", "#work\nowner:: Alice"],
    ["owner:: Alice\r\nrole:: lead", "#work\r\nowner:: Alice\r\nrole:: lead"],
    ["owner:: Alice\nHello", "owner:: Alice\nHello #work"],
    ["id:: 6512a0f0-0000-4000-8000-000000000001\nTODO Hello", "id:: 6512a0f0-0000-4000-8000-000000000001\nTODO Hello #work"],
    ["Hello\nowner:: Alice", "Hello #work\nowner:: Alice"],
    ["TODO Hello\nowner:: Alice", "TODO Hello #work\nowner:: Alice"],
    ["TODO", "TODO #work"],
    ["## Hello\nbody", "## Hello #work\nbody"],
    ["SCHEDULED: <2026-12-24 Thu>", "#work\nSCHEDULED: <2026-12-24 Thu>"],
    ["SCHEDULED: <2026-12-24 Thu>\nHello", "SCHEDULED: <2026-12-24 Thu>\nHello #work"],
    ["DEADLINE: <2026-12-24 Thu>\nowner:: Alice", "#work\nDEADLINE: <2026-12-24 Thu>\nowner:: Alice"],
    [LOG, `#work\n${LOG}`],
    [`${LOG}\nHello`, `${LOG}\nHello #work`],
    ["```js\nx\n```", "#work\n```js\nx\n```"],
    ["", "#work"],
    ["\nbody", "#work\nbody"],
  ])("%j gets the tag on its title and loses only the tag on the way back", (raw, tagged) => {
    load("Board\ntine.view:: board\ntine.group-by:: tags", { card: raw, plain: "Plain", "in-work": "Other #work" });
    const root = mount(() => <Block id="host" />);
    drag(root, "card", "work");
    expect(doc.byId.card.raw).toBe(tagged);
    undo();
    expect(doc.byId.card.raw).toBe(raw);
    drag(root, "card", "work");
    drag(root, "card", null);
    expect(doc.byId.card.raw).toBe(raw);
    undo();
    expect(doc.byId.card.raw).toBe(tagged);
    expect([doc.byId.plain.raw, doc.byId["in-work"].raw]).toEqual(["Plain", "Other #work"]);
  });

  it("swaps the tag of a card that has rows only", () => {
    load("Board\ntine.view:: board\ntine.group-by:: tags", { card: "#home\nowner:: Alice", plain: "Plain", "in-work": "Other #work" });
    const root = mount(() => <Block id="host" />);
    drag(root, "card", "work");
    expect(doc.byId.card.raw).toBe("#work\nowner:: Alice");
  });

  it.each([
    ["owner:: x\n#home\nsee #home notes", "owner:: x\n#work\nsee #home notes", "owner:: x\n\nsee #home notes"],
    ["owner:: x\n#home\nbody text", "owner:: x\n#work\nbody text", "owner:: x\n\nbody text"],
    ["owner:: x\n#home", "owner:: x\n#work", "owner:: x\n"],
  ])("%j with the tag alone on its title keeps every other line", (raw, moved, gone) => {
    load("Board\ntine.view:: board\ntine.group-by:: tags", { card: raw, plain: "Plain", "in-work": "Other #work" });
    const root = mount(() => <Block id="host" />);
    drag(root, "card", "work");
    expect(doc.byId.card.raw).toBe(moved);
    undo();
    expect(doc.byId.card.raw).toBe(raw);
    drag(root, "card", null);
    expect(doc.byId.card.raw).toBe(gone);
  });

  it("moves a card whose date stands behind its tag there, back and out", () => {
    const raw = "#home SCHEDULED: <2026-12-24 Thu>";
    load("Board\ntine.view:: board\ntine.group-by:: tags", { card: raw, plain: "Plain", "in-work": "Other #work", "in-home": "Other #home" });
    const root = mount(() => <Block id="host" />);
    drag(root, "card", "work");
    expect(doc.byId.card.raw).toBe("#work SCHEDULED: <2026-12-24 Thu>");
    drag(root, "card", "home");
    expect(doc.byId.card.raw).toBe(raw);
    drag(root, "card", null);
    expect(doc.byId.card.raw).toBe("SCHEDULED: <2026-12-24 Thu>");
    drag(root, "card", "work");
    expect(doc.byId.card.raw).toBe("#work\nSCHEDULED: <2026-12-24 Thu>");
  });

  describe("the first block of a page", () => {
    const board = (card: string, preBlock: string | null = null, children: string[] = []) => {
      load("Board\ntine.view:: board\ntine.group-by:: tags", { card, plain: "Plain", "in-work": "Other #work" });
      const root = mount(() => <Block id="host" />);
      // The page a query's card lives on: the card is its first block.
      setDoc("byId", "card", { ...doc.byId.card, page: "Cards", parent: null, children });
      for (const id of children) setDoc("byId", id, { id, raw: "child", collapsed: false, parent: "card", page: "Cards", children: [] });
      setDoc("pages", 1, { name: "Cards", kind: "page", title: "Cards", preBlock, roots: ["card"], format: "md", readOnly: false, guide: false });
      return root;
    };
    it.each([
      ["#home\nalias:: Project", "\nalias:: Project"],
      ["#home\r\nalias:: Project", "\r\nalias:: Project"],
      ["#home #home\nalias:: Project\nicon:: x", "\nalias:: Project\nicon:: x"],
      ["alias:: Project\n#home", "alias:: Project\n#home"],
      ["#home\nid:: 6512a0f0-0000-4000-8000-000000000001", "id:: 6512a0f0-0000-4000-8000-000000000001"],
    ])("%j stays a block when its tag goes", (raw, gone) => {
      drag(board(raw), "card", null);
      expect(doc.byId.card.raw).toBe(gone);
      expect(projectPage("Cards")!.dto).toMatchObject({ pre_block: null, blocks: [{ raw: gone }] });
    });

    it.each([["below the page's properties", "title:: Cards", []], ["with a child", null, ["child"]]] as [string, string | null, string[]][])(
      "%s is an ordinary card", (_where, preBlock, children) => {
        const root = board("owner:: Alice", preBlock, children);
        drag(root, "card", "work");
        expect(doc.byId.card.raw).toBe("#work\nowner:: Alice");
        drag(root, "card", null);
        expect(doc.byId.card.raw).toBe("owner:: Alice");
        expect(projectPage("Cards")!.dto).toMatchObject({ pre_block: preBlock, blocks: [{ raw: "owner:: Alice" }] });
      });

    it.each(["alias:: Project", "alias:: Project\r\nicon:: x"])("%j holds the page's properties and takes no tag", (raw) => {
      drag(board(raw), "card", "work");
      expect(doc.byId.card.raw).toBe(raw);
      expect(projectPage("Cards")!.dto).toMatchObject({ pre_block: raw, blocks: [] });
    });
  });
});

describe("a column named like a property Tine keeps for itself", () => {
  const ROW = "Row\nid:: a1\nID:: a2\ncollapsed:: true\nlogseq.order-list-type:: number\ntine.view:: outline\nowner:: Ada";
  const key = (init: KeyboardEventInit) => window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  const open = (field: string, type: string) => {
    load(`Table\ntine.view:: table\ntine.fields:: ${field}=${type}`, { row: ROW });
    const root = mount(() => <Block id="host" />);
    const col = [...root.querySelectorAll<HTMLElement>("[data-sheet-field-header]")].findIndex((el) => el.dataset.sheetField === `prop:${field}`) + 1;
    return { root, cell: root.querySelector<HTMLElement>(`.sheet-cell[data-row="0"][data-col="${col}"]`)! };
  };

  it.each([
    ["id", "text", "a1"], ["ID", "text", "a1"], ["id", "number", "a1"],
    ["collapsed", "text", "true"], ["logseq.order-list-type", "text", "number"], ["tine.view", "text", "outline"],
  ])("%s=%s shows the value and no gesture writes it", (field, type, shown) => {
    const { root, cell } = open(field, type);
    expect(cell.textContent!.replace("⋮", "").trim()).toBe(shown);
    cell.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    cell.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 0 }));
    cell.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    cell.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
    expect(root.querySelector("input.sheet-prop-input")).toBeNull();
    for (const init of [{ key: "Enter" }, { key: "x" }, { key: "Delete" }, { key: "Backspace" }]) {
      key(init);
      expect(root.querySelector("input.sheet-prop-input"), init.key).toBeNull();
    }
    expect(doc.byId.row.raw).toBe(ROW);
  });

  it("a checkbox or a choice list over one does not write it either", () => {
    let { cell } = open("collapsed", "checkbox");
    cell.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
    expect(doc.byId.row.raw).toBe(ROW);
    while (cleanups.length) cleanups.pop()!();
    ({ cell } = open("id", "enum:b1,c1"));
    for (const control of cell.querySelectorAll<HTMLElement>("button:not(.sheet-cell-handle), .sheet-chip")) control.click();
    expect(document.querySelector(".context-menu, .ctx-menu")).toBeNull();
    expect(doc.byId.row.raw).toBe(ROW);
  });

  it("a property of the user's own keeps its editor", () => {
    const { root, cell } = open("owner", "text");
    cell.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
    const editor = root.querySelector<HTMLInputElement>("input.sheet-prop-input")!;
    editor.value = "Bea";
    editor.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    expect(doc.byId.row.raw).toBe(ROW.replace("Ada", "Bea"));
    undo();
    expect(doc.byId.row.raw).toBe(ROW);
  });
});

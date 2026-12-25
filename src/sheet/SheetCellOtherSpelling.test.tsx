// Sheet edit gestures keep each authored property spelling.
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { Block } from "../render/BlockView";
import { ContextMenu } from "../actions/ContextMenu";
import { DatePicker } from "../components/DatePicker";
import * as parser from "../text/parse";
import { resetStore } from "../document";
import { undoTopTag } from "../document/history";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { closeDatePicker, setWorkflow } from "../ui";
import { resetCellSelectionForTests } from "./selection";
import { setToasts, toasts } from "../toasts";

const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null, markDirty: vi.fn() }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : saveFixture.actual?.[key as string],
  has: () => true,
}));

beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await parser.initParser();
});

afterEach(() => {
  closeDatePicker();
  vi.restoreAllMocks();
  resetCellSelectionForTests();
  resetStore();
  setToasts([]);
  setWorkflow("todo");
  saveFixture.markDirty.mockClear();
  document.body.innerHTML = "";
});

function page(roots: string[], format: "md" | "org" = "md"): FeedPage {
  return { name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots, format, readOnly: false, guide: false, ...pageNow() };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function load(byId: Record<string, StoreNode>, root: string, format: "md" | "org" = "md") {
  setDoc({ byId, pages: [page([root], format)], feed: ["Sheet"], loaded: true });
}

function mount(view: () => JSX.Element) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(view, host);
  return { root: host, dispose };
}

function cell(root: HTMLElement, row: number, field: string, gridId = "table"): HTMLElement {
  const headers = [...root.querySelectorAll<HTMLElement>("[data-sheet-field-header]")];
  const col = headers.findIndex((h) => h.dataset.sheetField === field) + 1;
  if (!col) throw new Error(`missing column ${field}`);
  const el = root.querySelector<HTMLElement>(`.sheet-cell[data-sheet-grid-id="${gridId}"][data-row="${row}"][data-col="${col}"]`);
  if (!el) throw new Error(`missing cell ${row},${field}`);
  return el;
}

function keydown(target: EventTarget, key: string) {
  target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
}

function typeInto(root: HTMLElement, target: HTMLElement, value: string) {
  target.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
  const editor = root.querySelector<HTMLInputElement>("input.sheet-prop-input");
  if (!editor) throw new Error("no cell editor");
  editor.value = value;
  keydown(editor, "Enter");
}

function clickMenuItem(label: string) {
  const item = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((el) => el.textContent?.trim() === label);
  if (!item) throw new Error(`missing menu item ${label}`);
  item.click();
}

function expectWritten(id: string, raw: string, undoBefore: string | null) {
  expect(doc.byId[id].raw).toBe(raw);
  expect(undoTopTag()).not.toBe(undoBefore);
  expect(saveFixture.markDirty).toHaveBeenCalledTimes(1);
  expect(toasts().filter((t) => t.kind === "error")).toEqual([]);
}

describe("the cell of an `id` column shows the block's id and never edits it", () => {
  const md = (...rows: string[]) => ["TODO first", ...rows].join("\n");
  const org = (...ids: string[]) => ["TODO first", ":PROPERTIES:", ...ids.map(id => `:id: ${id}`), ":END:"].join("\n");
  it.each([
    ["md", md("id:: ", "id:: a1"), "a1"],
    ["md", md("id::   ", "ID:: a1", "id:: b2"), "a1"],
    ["md", md("id:: a1", "id:: b2"), "a1"],
    ["md", md("owner:: Ada", "#+id: z", "id:: a1"), "a1"],
    ["md", md("id:: ", "id:: "), ""],
    ["md", md("owner:: Ada", "#+id: z"), ""],
    ["org", org("", "a1"), "a1"],
    ["org", org("a1", "b2"), "a1"],
  ] as const)("%s %j", (format, raw, shown) => {
    const view = format === "md" ? "Table\ntine.view:: table\ntine.fields:: id=text"
      : "Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: id=text\n:END:";
    load({ table: node("table", view, null, ["r1"]), r1: node("r1", raw, "table") }, "table", format);
    const { root, dispose } = mount(() => <Block id="table" />);
    try {
      expect(cell(root, 0, "prop:id").textContent!.replace("⋮", "").trim()).toBe(shown);
      cell(root, 0, "prop:id").dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
      expect(root.querySelector("input.sheet-prop-input")).toBeNull();
      expect(doc.byId.r1.raw).toBe(raw);
    } finally { dispose(); }
  });
});

describe("cells read the last value and update every matching property", () => {
  it.each([["\n"], ["\r\n"]])("typing in a Ready text column beside `ready:: false` (newline %j)", (nl) => {
    const raw = `Row${nl}ready:: false`;
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: Ready=text;ready=checkbox", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    const undoBefore = undoTopTag();
    typeInto(root, cell(root, 0, "prop:Ready"), "yes");
    expectWritten("r1", `Row${nl}ready:: yes`, undoBefore);
    dispose();
  });

  it.each([["Shipped", "shipped", "shipped:: true"], ["shipped", "Shipped", "Shipped:: true"], ["a_b", "a-b", "a-b:: false"], ["Ship_Ped", "ship-ped", "ship-ped:: true"]])(
    "clicking the %s checkbox beside `%s` (column orders swapped too)", (column, other, line) => {
      for (const fields of [`${column}=checkbox;${other}=checkbox`, `${other}=checkbox;${column}=checkbox`]) {
        const raw = `Row\n${line}`;
        load({
          table: node("table", `Table\ntine.view:: table\ntine.fields:: ${fields}`, null, ["r1"]),
          r1: node("r1", raw, "table"),
        }, "table");
        const { root, dispose } = mount(() => <Block id="table" />);
        const undoBefore = undoTopTag();
        const label = fields.split("=")[0];
        const box = cell(root, 0, `prop:${label}`).querySelector<HTMLInputElement>('input[type="checkbox"]')!;
        expect(root.querySelectorAll("[data-sheet-field-header]")).toHaveLength(1);
        const checked = line.endsWith("true");
        expect(box.checked).toBe(checked);
        box.click();
        expectWritten("r1", `Row\n${other}:: ${!checked}`, undoBefore);
        expect(box.checked).toBe(!checked);
        dispose();
        resetStore();
        setToasts([]);
        saveFixture.markDirty.mockClear();
      }
    });

  it("a row holding `Ready:: yes` and `ready:: true` edits and clears both lines", () => {
    const raw = "Row\nReady:: yes\nready:: true";
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: Ready=text;ready=checkbox", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    const undoBefore = undoTopTag();
    expect(cell(root, 0, "prop:Ready").textContent).toContain("true");
    typeInto(root, cell(root, 0, "prop:Ready"), "maybe");
    expectWritten("r1", "Row\nReady:: maybe\nready:: maybe", undoBefore);
    typeInto(root, cell(root, 0, "prop:Ready"), "");
    expect(doc.byId.r1.raw).toBe("Row");
    expect(cell(root, 0, "prop:Ready").textContent).not.toContain("maybe");
    dispose();
  });

  it.each([
    ["Row\nReady:: true\nready:: false", "false"], ["Row\nReady:: true\nready:: false", " false "], ["Row\nother:: x", ""],
    ["Row\nReady:: a\nReady::", ""], ["Row\nReady::\nReady:: a", "a"], ["Row\nReady::", ""],
  ])("a cell of %j closed as it opened (%j) writes nothing", (raw, value) => {
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: Ready=text", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    const undoBefore = undoTopTag();
    typeInto(root, cell(root, 0, "prop:Ready"), value);
    expect([doc.byId.r1.raw, undoTopTag()]).toEqual([raw, undoBefore]);
    expect(root.querySelector("input.sheet-prop-input")).toBeNull();
    dispose();
  });

  it("leaving an untouched cell keeps a value that changed while it was open", () => {
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: Ready=text", null, ["r1"]),
      r1: node("r1", "Row\nReady:: a", "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    cell(root, 0, "prop:Ready").dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
    setDoc("byId", "r1", "raw", "Row\nReady:: b");
    root.querySelector("input.sheet-prop-input")!.dispatchEvent(new FocusEvent("blur"));
    expect(doc.byId.r1.raw).toBe("Row\nReady:: b");
    expect(root.querySelector("input.sheet-prop-input")).toBeNull();
    dispose();
  });

  it("an observed column and an added field reuse the existing column label", () => {
    const raw = "Row\nready:: false";
    load({
      table: node("table", "Table\ntine.view:: table", null, ["r1", "r2"]),
      r1: node("r1", raw, "table"),
      r2: node("r2", "Other\nReady:: yes", "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    const undoBefore = undoTopTag();
    expect(root.querySelectorAll("[data-sheet-field-header]")).toHaveLength(1);
    typeInto(root, cell(root, 1, "prop:ready"), "no");
    expectWritten("r2", "Other\nReady:: no", undoBefore);
    dispose();

    resetStore();
    setToasts([]);
    saveFixture.markDirty.mockClear();
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: ready=checkbox", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table");
    const added = mount(() => <Block id="table" />);
    added.root.querySelector<HTMLElement>(".sheet-add-column-ghost")!.click();
    const name = added.root.querySelector<HTMLInputElement>("input.sheet-add-field-input")!;
    name.value = "Ready";
    keydown(name, "Enter");
    expect(added.root.querySelectorAll("[data-sheet-field-header]")).toHaveLength(1);
    const undoBeforeAdd = undoTopTag();
    cell(added.root, 0, "prop:ready").querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
    expectWritten("r1", "Row\nready:: true", undoBeforeAdd);
    added.dispose();
  });

  it("the enum menu and the date picker update every authored line", () => {
    // The chip shows the last accepted enum option.
    const raw = "Row\nstatus:: todo\nStatus:: done\nDue:: 2026-07-08";
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: status=enum:todo,doing,done;due=date", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table");
    const { root, dispose } = mount(() => (
      <>
        <Block id="table" />
        <ContextMenu />
        <DatePicker />
      </>
    ));
    const undoBefore = undoTopTag();
    const chip = cell(root, 0, "prop:status").querySelector<HTMLElement>(".sheet-tag-chip")!;
    expect(chip.textContent).toContain("done");
    chip.click();
    clickMenuItem("doing");
    expectWritten("r1", "Row\nstatus:: doing\nStatus:: doing\nDue:: 2026-07-08", undoBefore);
    cell(root, 0, "prop:due").click();
    const day10 = [...document.querySelectorAll<HTMLElement>(".date-picker .dp-cell")].find((el) => el.textContent?.trim() === "10");
    day10!.click();
    expect(doc.byId.r1.raw).toBe("Row\nstatus:: doing\nStatus:: doing\nDue:: 2026-07-10");
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(2);
    dispose();
  });

  it("an Org drawer `:ready: false` under a Ready column is kept", () => {
    const raw = "Row\n:PROPERTIES:\n:ready: false\n:END:";
    load({
      table: node("table", "Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: Ready=text;ready=checkbox\n:END:", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table", "org");
    const { root, dispose } = mount(() => <Block id="table" />);
    const undoBefore = undoTopTag();
    typeInto(root, cell(root, 0, "prop:Ready"), "yes");
    expectWritten("r1", "Row\n:PROPERTIES:\n:ready: yes\n:END:", undoBefore);
    dispose();
  });

  it("a board drag between property groups retains the card's authored key", () => {
    const raw = "Card\nStatus:: doing";
    load({
      board: node("board", "Board\ntine.view:: board\ntine.group-by:: prop:status\ntine.fields:: status=enum:todo,doing", null, ["card", "other"]),
      card: node("card", raw, "board"),
      other: node("other", "Other\nstatus:: todo", "board"),
    }, "board");
    const { root, dispose } = mount(() => <Block id="board" />);
    const undoBefore = undoTopTag();
    const card = root.querySelector<HTMLElement>('[data-block-id="card"]')!;
    const target = root.querySelector<HTMLElement>('[data-board-col="0"]')!;
    const elementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;
    try {
      const at = (type: string, x: number) => new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: 0 });
      card.dispatchEvent(at("pointerdown", 0));
      window.dispatchEvent(at("pointermove", 12));
      window.dispatchEvent(at("pointerup", 12));
    } finally {
      document.elementFromPoint = elementFromPoint;
    }
    expectWritten("card", "Card\nStatus:: todo", undoBefore);
    dispose();
  });
});

/** The property values each cell write asked the core for, in order. */
function propertyWrites(): { calls: () => unknown[] } {
  const edit = vi.spyOn(parser, "editBlock");
  return { calls: () => edit.mock.calls.map(([, , request]) => (request as { value?: unknown }).value) };
}

describe("after a write the control shows the saved value and the gesture is over", () => {
  it.each([["Shipped", "shipped", "shipped:: true"], ["shipped", "Shipped", "Shipped:: true"], ["a_b", "a-b", "a-b:: false"], ["Ship_Ped", "ship-ped", "ship-ped:: true"]])(
    "a %s checkbox beside `%s` toggles the authored value twice", (column, other, line) => {
      for (const fields of [`${column}=checkbox;${other}=checkbox`, `${other}=checkbox;${column}=checkbox`]) {
        const raw = `Row\n${line}`;
        load({
          table: node("table", `Table\ntine.view:: table\ntine.fields:: ${fields}`, null, ["r1"]),
          r1: node("r1", raw, "table"),
        }, "table");
        const { root, dispose } = mount(() => <Block id="table" />);
        const writes = propertyWrites();
        const label = fields.split("=")[0];
        const box = () => cell(root, 0, `prop:${label}`).querySelector<HTMLInputElement>('input[type="checkbox"]')!;
        const checked = line.endsWith("true");
        expect(box().checked).toBe(checked);
        box().click();
        expect(doc.byId.r1.raw).toBe(`Row\n${other}:: ${!checked}`);
        expect(box().checked).toBe(!checked);
        box().click();
        expect(doc.byId.r1.raw).toBe(raw);
        expect(box().checked).toBe(checked);
        expect(writes.calls()).toEqual([String(!checked), String(checked)]);
        dispose();
        vi.restoreAllMocks();
        resetStore();
        setToasts([]);
      }
    });

  it("a `ready` checkbox follows the last line when the other spelling is also present", () => {
    const raw = "Row\nReady:: true\nready:: yes";
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: ready=checkbox;Ready=text", null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    expect(cell(root, 0, "prop:ready").textContent).toContain("yes");
    expect(cell(root, 0, "prop:ready").querySelector('input[type="checkbox"]')).toBeNull();
    setDoc("byId", "r1", "raw", "Row\nReady:: true\nready:: false");
    const box = cell(root, 0, "prop:ready").querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    expect(box.checked).toBe(false);
    box.click();
    expect(doc.byId.r1.raw).toBe("Row\nReady:: true\nready:: true");
    expect(box.checked).toBe(true);
    dispose();
  });

  it("a checkbox refused for any other reason (a read-only page) also keeps the saved value", () => {
    const raw = "Row\nready:: false";
    setDoc({
      byId: {
        table: node("table", "Table\ntine.view:: table\ntine.fields:: ready=checkbox", null, ["r1"]),
        r1: node("r1", raw, "table"),
      },
      pages: [{ ...page(["table"]), readOnly: true }], feed: ["Sheet"], loaded: true,
    });
    const { root, dispose } = mount(() => <Block id="table" />);
    const box = cell(root, 0, "prop:ready").querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    box.click();
    expect(doc.byId.r1.raw).toBe(raw);
    expect(box.checked).toBe(false);
    dispose();
  });

  it.each(["text", "checkbox", "date"])("writes a %s cell into an Org drawer whose closer has text after it", (type) => {
    const raw = "Row\n:PROPERTIES:\n:kept: original\n:END: trailing";
    load({
      table: node("table", `Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: ready=${type}\n:END:`, null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table", "org");
    const { root, dispose } = mount(() => <><Block id="table" /><DatePicker /></>);
    try {
      const target = cell(root, 0, "prop:ready");
      if (type === "text") {
        typeInto(root, target, "Tuesday");
      } else if (type === "checkbox") {
        target.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
      } else {
        target.click();
        document.querySelector<HTMLButtonElement>('.date-picker button[data-day="10"]')!.click();
      }
      const value = { text: "Tuesday", checkbox: "true", date: "\\S.*10.*" }[type];
      expect(doc.byId.r1.raw).toMatch(new RegExp(
        `^Row\n:PROPERTIES:\n:kept: original\n:ready: ${value}\n:END: trailing$`,
      ));
      expect(toasts().filter((toast) => toast.kind === "error")).toEqual([]);
    } finally { dispose(); }
  });

  it.each(["text", "checkbox", "date"])("keeps the %s cell's edit state when the write is refused", (type) => {
    const raw = "Row\n:PROPERTIES:\n:kept: original\n:END:";
    load({
      table: node("table", `Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: bad:key=${type}\n:END:`, null, ["r1"]),
      r1: node("r1", raw, "table"),
    }, "table", "org");
    const { root, dispose } = mount(() => <><Block id="table" /><DatePicker /></>);
    try {
      const target = cell(root, 0, "prop:bad:key");
      if (type === "text") {
        typeInto(root, target, "Tuesday");
        expect(root.querySelector<HTMLInputElement>("input.sheet-prop-input")?.value).toBe("Tuesday");
      } else if (type === "checkbox") {
        const box = target.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
        box.click();
        expect(box.checked).toBe(false);
      } else {
        target.click();
        document.querySelector<HTMLButtonElement>('.date-picker button[data-day="10"]')!.click();
        expect(document.querySelector(".date-picker")).not.toBeNull();
      }
      expect(doc.byId.r1.raw).toBe(raw);
      expect(saveFixture.markDirty).not.toHaveBeenCalled();
      expect(toasts().filter((toast) => toast.kind === "error")).toHaveLength(1);
    } finally { dispose(); }
  });

  const picker = () => document.querySelector<HTMLElement>(".date-picker");
  const dismissals: [string, () => void][] = [
    ["day selection", () => [...picker()!.querySelectorAll<HTMLElement>(".dp-cell")].find((el) => el.textContent?.trim() === "10")!.click()],
    ["Done", () => [...picker()!.querySelectorAll<HTMLElement>(".dp-btn")].find((el) => !el.classList.contains("dp-clear"))!.click()],
    ["backdrop click", () => document.querySelector<HTMLElement>(".dp-overlay")!.click()],
    ["backdrop right-click", () => document.querySelector<HTMLElement>(".dp-overlay")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }))],
    ["Enter", () => keydown(picker()!.querySelector<HTMLElement>(".dp-cell")!, "Enter")],
    ["Clear", () => picker()!.querySelector<HTMLElement>(".dp-clear")!.click()],
  ];
  const rows: [string, string][] = [
    ["date", "Due:: 2026-07-08"],
    ["date", "due:: 2026-07-01\nDue:: 2026-07-08"],
    ["datetime", "Due:: 2026-07-08 09:30"],
    ["datetime", "due:: 2026-07-01 08:00\nDue:: 2026-07-08 09:30"],
  ];
  it.each(rows)("a %s cell closes the picker on every dismissal (row %j)", (type, lines) => {
    for (const [name, dismiss] of dismissals) {
      const raw = `Row\n${lines}`;
      load({
        table: node("table", `Table\ntine.view:: table\ntine.fields:: due=${type}`, null, ["r1"]),
        r1: node("r1", raw, "table"),
      }, "table");
      const { root, dispose } = mount(() => (
        <>
          <Block id="table" />
          <DatePicker />
        </>
      ));
      const due = cell(root, 0, "prop:due");
      (due.querySelector<HTMLElement>(".date-chip") ?? due).click();
      expect(picker(), name).not.toBeNull();
      const writes = propertyWrites();
      dismiss();
      expect(picker(), name).toBeNull();
      expect(document.querySelector(".dp-overlay"), name).toBeNull();
      const all = lines.split("\n");
      const value = all.at(-1)!.split(":: ")[1];
      const picked = "2026-07-10" + value.slice(10);
      const expected = name === "Clear" ? [] : name === "day selection"
        ? all.map(line => line.split(":: ")[0] + ":: " + picked) : all;
      expect(doc.byId.r1.raw, name).toBe(["Row", ...expected].join("\n"));
      expect(toasts().filter((t) => t.kind === "error"), name).toEqual([]);
      // A press outside with nothing chosen writes nothing.
      expect(writes.calls(), name).toHaveLength(name.startsWith("backdrop") ? 0 : 1);
      dispose();
      vi.restoreAllMocks();
      closeDatePicker();
      resetStore();
      setToasts([]);
    }
  });
});

describe("cells without another spelling write as before", () => {
  it("checkbox, text and clear give develop's bytes", () => {
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: ready=checkbox;Status=text", null, ["r1", "r2"]),
      r1: node("r1", "Row\nready:: false", "table"),
      r2: node("r2", "Plain", "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    cell(root, 0, "prop:ready").querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
    expect(doc.byId.r1.raw).toBe("Row\nready:: true");
    typeInto(root, cell(root, 1, "prop:Status"), "yes");
    expect(doc.byId.r2.raw).toBe("Plain\nStatus:: yes");
    expect(toasts().filter((t) => t.kind === "error")).toEqual([]);
    dispose();
  });

  it("a declared `bad:key` column refuses the value visibly", () => {
    load({
      table: node("table", "Table\ntine.view:: table\ntine.fields:: bad:key=text", null, ["r1"]),
      r1: node("r1", "Row", "table"),
    }, "table");
    const { root, dispose } = mount(() => <Block id="table" />);
    typeInto(root, cell(root, 0, "prop:bad:key"), "x");
    expect(doc.byId.r1.raw).toBe("Row");
    expect(toasts().filter((t) => t.kind === "error").map((t) => t.message)).toEqual([
      "Couldn't change that cell to “x”: the page is read-only, the row is gone, or the value doesn't fit the column.",
    ]);
    dispose();
  });
});

it.each([
  ["md", "Table\ntine.view:: table\ntine.fields:: Due Date=text", "Row\nkept:: original", "Row\nDue_Date:: old", "Row\nkept:: original\ndue-date:: Friday"],
  ["org", "Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: Due Date=text\n:END:", "Row\n:PROPERTIES:\n:kept: original\n:END:", "Row\n:PROPERTIES:\n:Due_Date: old\n:END:", "Row\n:PROPERTIES:\n:kept: original\n:due-date: Friday\n:END:"],
] as const)("writes the hyphen spelling for a new Due Date cell in %s", (format, owner, missing, existing, inserted) => {
  load({
    table: node("table", owner, null, ["r1", "r2"]),
    r1: node("r1", existing, "table"),
    r2: node("r2", missing, "table"),
  }, "table", format);
  const { root, dispose } = mount(() => <Block id="table" />);
  try {
    const undoBefore = undoTopTag();
    typeInto(root, cell(root, 0, "prop:Due Date"), "updated");
    expectWritten("r1", existing.replace("old", "updated"), undoBefore);
    const undoAfter = undoTopTag();
    typeInto(root, cell(root, 1, "prop:Due Date"), "");
    expect(root.querySelector("input.sheet-prop-input")).toBeNull();
    expect(doc.byId.r2.raw).toBe(missing);
    expect(undoTopTag()).toBe(undoAfter);
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(1);
    expect(toasts().filter((toast) => toast.kind === "error")).toEqual([]);
    typeInto(root, cell(root, 1, "prop:Due Date"), "Friday");
    expect(doc.byId.r2.raw).toBe(inserted);
    expect(cell(root, 1, "prop:Due Date").textContent).toContain("Friday");
    expect(root.querySelector("input.sheet-prop-input")).toBeNull();
    expect(doc.byId.table.raw).toBe(owner);
    expect(undoTopTag()).not.toBe(undoAfter);
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(2);
    expect(toasts().filter((toast) => toast.kind === "error")).toEqual([]);
  } finally {
    dispose();
  }
});

it("creates space-named fields from the checkbox and date picker", () => {
  load({
    table: node("table", "Table\ntine.view:: table\ntine.fields:: Is Ready=checkbox;Due Date=date", null, ["r1"]),
    r1: node("r1", "Row", "table"),
  }, "table");
  const { root, dispose } = mount(() => <><Block id="table" /><DatePicker /></>);
  try {
    const box = () => cell(root, 0, "prop:Is Ready").querySelector<HTMLInputElement>(".sheet-checkbox")!;
    box().click();
    const checkboxWrite = doc.byId.r1.raw;
    const checked = box().checked;
    cell(root, 0, "prop:Due Date").click();
    document.querySelector<HTMLElement>('.date-picker [data-day="10"]')!.click();
    expect(checkboxWrite).toBe("Row\nis-ready:: true");
    expect(checked).toBe(true);
    expect(doc.byId.r1.raw).toMatch(/^Row\nis-ready:: true\ndue-date:: \d{4}-\d{2}-10$/);
    expect(cell(root, 0, "prop:Due Date").querySelector(".date-chip")).not.toBeNull();
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(2);
    expect(toasts().filter((toast) => toast.kind === "error")).toEqual([]);
  } finally {
    dispose();
  }
});

it("creates a space-named field when dragging an ungrouped board card", () => {
  const owner = "Board\ntine.view:: board\ntine.group-by:: prop:Review State\ntine.fields:: Review State=enum:todo,doing";
  load({ board: node("board", owner, null, ["card"]), card: node("card", "Card", "board") }, "board");
  const { root, dispose } = mount(() => <Block id="board" />);
  const elementFromPoint = document.elementFromPoint;
  try {
    const card = root.querySelector<HTMLElement>('[data-block-id="card"]')!;
    const target = root.querySelector<HTMLElement>('[data-board-col="0"]')!;
    document.elementFromPoint = () => target;
    const at = (type: string, x: number) => new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x });
    const undoBefore = undoTopTag();
    card.dispatchEvent(at("pointerdown", 0));
    window.dispatchEvent(at("pointermove", 12));
    window.dispatchEvent(at("pointerup", 12));
    expectWritten("card", "Card\nreview-state:: todo", undoBefore);
    expect(root.querySelector('[data-board-col="0"] [data-block-id="card"]')).not.toBeNull();
    expect(doc.byId.board.raw).toBe(owner);
  } finally {
    document.elementFromPoint = elementFromPoint;
    dispose();
  }
});

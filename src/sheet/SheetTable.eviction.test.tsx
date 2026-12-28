// og 15a K17a: an open sheet prop-cell draft pins its row's page in the working
// set, so loading many other pages cannot evict the row and silently discard
// the typed draft. Eviction runs through the real ensurePageLoaded path.
import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
vi.mock("../interface/backend", async (importOriginal) => ({ ...(await importOriginal<typeof import("../interface/backend")>()), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom: async () => {} }), Webview: { getByLabel: async () => ({ setZoom: async () => {} }) } }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async (cmd: string) => cmd === "workspace_window_prepare" ? "ws-main-1" : undefined) }));
import { render } from "solid-js/web";
import { SheetTable } from "./SheetTable";
import { initParser } from "../text/parse";
import { deleteBlock, ensurePageLoaded, loadedPage, resetStore } from "../document";
import { doc, setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import { untakenTexts } from "../document/workingSet";
import type { PageDto, RefGroup } from "../types";
import { ResultsTicket } from "../document/queryResultsEpoch";
import { dismissToast, toasts } from "../toasts";
import { mainWindow, windowById } from "../windowRealm";
import { disposeWorkspaceWindow, installWorkspaceWindowShell, openRouteInNewWindow, resetWorkspaceWindowsForTest } from "../workspaceWindows";

beforeAll(async () => { await initParser(); });
afterEach(() => { resetStore(); document.body.innerHTML = ""; });

const page = (name: string, roots: string[]): FeedPage =>
  ({ name, kind: "page", title: name, preBlock: null, roots, format: "md", readOnly: false, guide: false, ...pageNow() });
const node = (id: string, raw: string, pageName: string): StoreNode =>
  ({ id, raw, collapsed: false, parent: null, page: pageName, children: [], ...blockNow() });
const filler = (name: string): PageDto =>
  ({ name, kind: "page", title: name, pre_block: null, blocks: [{ id: `${name}-b`, raw: `${name} body`, collapsed: false, children: [] }] } as PageDto);

describe("sheet prop-cell draft and working-set eviction (K17a)", () => {
  it("keeps the row's page loaded while its cell draft is open, and the draft commits", () => {
    setDoc({ byId: { table: node("table", "Table\ntine.view:: table", "Sheet"), r1: node("r1", "Row one\nowner:: old", "Remote") },
      pages: [page("Sheet", ["table"]), page("Remote", ["r1"])], feed: ["Sheet"], loaded: true });
    // Query rows carry the provenance of the settled answer that produced them.
    const groups = ResultsTicket.capture().adopt<RefGroup[]>([{ page: "Remote", kind: "page", blocks: [{ id: "r1", raw: "Row one\nowner:: old", collapsed: false, children: [] }], ...readNow() }])!;
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <SheetTable ownerId="table" rowSource="query" groups={groups} />, root);
    const cell = root.querySelector('.sheet-cell[data-sheet-grid-id="table"][data-row="0"][data-col="1"]') as HTMLElement;
    cell.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
    const input = root.querySelector("input.sheet-prop-input") as HTMLInputElement;
    expect(input, "prop input opened").not.toBeNull();
    expect(untakenTexts(), "a cell just opened holds nothing").toEqual([]);
    input.value = "Martin";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(untakenTexts(), "a close asks about the draft").toEqual([{ page: "Remote", text: "Martin", parts: [expect.anything()] }]);

    for (let i = 0; i < 90; i++) ensurePageLoaded(filler(`Filler ${i}`));

    expect(loadedPage("Remote"), "the drafted row's page was evicted").toBeTruthy();
    const open = root.querySelector("input.sheet-prop-input") as HTMLInputElement | null;
    expect(open?.value, "the typed draft is still open").toBe("Martin");
    open!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    expect(doc.byId.r1.raw).toBe("Row one\nowner:: Martin");
    expect(untakenTexts()).toEqual([]);

    // Each time a cell is opened and typed in, it is a new draft (its age starts again).
    const draftOfTyping = (value: string) => {
      (root.querySelector('.sheet-cell[data-sheet-grid-id="table"][data-row="0"][data-col="1"]') as HTMLElement)
        .dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
      const field = root.querySelector("input.sheet-prop-input") as HTMLInputElement;
      const type = (text: string) => { field.value = text; field.dispatchEvent(new Event("input", { bubbles: true })); };
      type(value);
      const [draft] = untakenTexts();
      type(`${value}!`);
      expect(untakenTexts()[0].parts[0], "typing on keeps the draft").toBe(draft.parts[0]);
      field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      return draft.parts[0];
    };
    expect(draftOfTyping("one")).not.toBe(draftOfTyping("two"));
    dispose();
  });

  // In its own window: the table goes away with the window, and nothing asked about the value.
  it.each([["native", false], ["user", false], ["native", true], ["user", true]] as const)("a number cell the column refused stays listed, with its copy, after its window closes (%s, its row deleted first: %s)", async (door, deleted) => {
    setDoc({ byId: { table: { ...node("table", "Table\ntine.view:: table\ntine.fields:: cost=number", "Sheet"), children: ["r1"] }, r1: { ...node("r1", "Row one\ncost:: 1", "Sheet"), parent: "table" } },
      pages: [page("Sheet", ["table"])], feed: ["Sheet"], loaded: true });
    vi.spyOn(mainWindow, "open").mockImplementation(() => {
      const frame = document.createElement("iframe"); document.body.append(frame);
      const win = frame.contentWindow as Window; win.focus = () => {}; win.close = () => frame.remove();
      return win;
    });
    const uninstall = installWorkspaceWindowShell((_id, mount) => render(() => <SheetTable ownerId="table" rowSource="children" />, mount));
    try {
      const id = openRouteInNewWindow({ kind: "page", name: "Sheet", pageKind: "page" })!;
      await vi.waitFor(() => expect(windowById(id)?.document.querySelector(".sheet-cell")).toBeTruthy());
      const win = windowById(id)!;
      const cell = win.document.querySelector('.sheet-cell[data-row="0"][data-col="1"]') as HTMLElement;
      cell.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
      const input = win.document.querySelector("input.sheet-prop-input") as HTMLInputElement;
      input.focus();
      input.value = "12x";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      if (deleted) deleteBlock("r1");
      expect(disposeWorkspaceWindow(id, door)).toBe(true);
      if (deleted) expect(doc.byId.r1).toBeUndefined();
      else expect(doc.byId.r1.raw).toBe("Row one\ncost:: 1");
      expect(untakenTexts()).toEqual([{ page: "Sheet", text: "12x", parts: [expect.anything()] }]);
      const kept = toasts().filter(toast => toast.copyText === "12x");
      expect(kept).toHaveLength(1);
      dismissToast(kept[0].id);
      expect(untakenTexts()).toEqual([]);
    } finally { uninstall(); resetWorkspaceWindowsForTest(); vi.restoreAllMocks(); }
  });
});

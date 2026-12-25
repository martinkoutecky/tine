// Text the properties panel could not write is unsaved work: closing Tine, leaving the panel, opening
// another one or closing its window asks about it or keeps it.
import { afterEach, beforeAll, beforeEach, expect, it, vi, type MockInstance } from "vitest";
vi.mock("../interface/backend", async (importOriginal) => ({ ...(await importOriginal<typeof import("../interface/backend")>()), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom: async () => {} }), Webview: { getByLabel: async () => ({ setZoom: async () => {} }) } }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async (cmd: string) => cmd === "workspace_window_prepare" ? "ws-main-1" : undefined) }));
import { Show } from "solid-js";
import { render } from "solid-js/web";
import { safeClose } from "../App";
import { overlayWindowId } from "../actions/transientLayers";
import { dismissTopTransient } from "../actions";
import { flushAllUnsettled, readPageProperty, readUnsavedReport, resetStore, setPageProperty } from "../document";
import { installDiskHost } from "../diskHost.test.support";
import { bindTestHost } from "../document/host/wiring.test.support";
import { doc, setDoc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { backend } from "../interface/backend";
import { openPagePropertiesFromRow } from "../query/queryPageProps";
import { clearSeededFacets } from "../text/facets";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import type { PageRead } from "../types";
import { closePageProps, openBlockProps, openPageProps, pagePropsPanel } from "../ui";
import { MAIN_WINDOW_ID, WindowContext, mainWindow, setActiveWindowId, windowById } from "../windowRealm";
import { disposeWorkspaceWindow, installWorkspaceWindowShell, openRouteInNewWindow, resetWorkspaceWindowsForTest } from "../workspaceWindows";
import { PageProps } from "./PageProps";

const cleanups: (() => void)[] = [];
let answer: boolean;
let confirm: MockInstance<ReturnType<typeof backend>["confirm"]>;
let disk: PageRead;
beforeAll(async () => { await initParser(); });
beforeEach(async () => {
  answer = false;
  confirm = vi.spyOn(backend(), "confirm").mockImplementation(async () => answer);
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  disk = { id: "pages/P.md", rev: "r1", name: "P", title: "P", kind: "page", format: "md", pre_block: "owner:: ann",
    blocks: [{ id: "a", raw: "task\nowner:: ann", collapsed: false, children: [] }] } as unknown as PageRead;
  const host = await bindTestHost();
  loadSingle(structuredClone(disk));
  clearSeededFacets();
  installDiskHost(host, { read: () => structuredClone(disk), write: (_k, dto) => { disk = { ...structuredClone(dto), id: disk.id, rev: "r2" } as PageRead; return "r2"; } });
  const root = document.createElement("div"); document.body.append(root);
  cleanups.push(render(() => <Show when={overlayWindowId() === MAIN_WINDOW_ID}><PageProps /></Show>, root));
});
afterEach(() => {
  closePageProps();
  resetWorkspaceWindowsForTest();
  setActiveWindowId(MAIN_WINDOW_ID);
  while (cleanups.length) cleanups.pop()!();
  safeClose.reset(); setToasts([]); resetStore(); vi.restoreAllMocks(); document.body.innerHTML = "";
});

const lock = (readOnly: boolean) => setDoc("pages", doc.pages.findIndex((p) => p.name === "P"), "readOnly", readOnly);
const type = (el: HTMLInputElement, value: string) => { el.value = value; el.dispatchEvent(new Event("input", { bubbles: true })); };
const owner = (at: Document = document) => [...at.querySelectorAll(".pp-field")].find((el) => el.querySelector(".pp-label")?.textContent === "owner")?.querySelector<HTMLInputElement>("input");
const click = (selector: string, at: Document = document) => at.querySelector<HTMLElement>(selector)!.click();
/** A panel holding `owner:: bob`, or a submitted Add of `reviewer:: eva`, on a page that takes no write. */
function hold(kind: "page" | "block", what: "owner" | "add", at: Document = document) {
  if (kind === "page") openPageProps("P", 20, 20); else openBlockProps("a", 20, 20);
  if (what === "owner") { type(owner(at)!, "bob"); lock(true); owner(at)!.dispatchEvent(new Event("blur")); }
  else {
    type(at.querySelector<HTMLInputElement>(".pp-add-key")!, "reviewer");
    type(at.querySelector<HTMLInputElement>(".pp-add-value")!, "eva");
    const button = at.querySelector<HTMLButtonElement>(".pp-add-commit")!;
    // Refused by the page, not by a locked form.
    const write = vi.spyOn(HTMLButtonElement.prototype, "disabled", "get").mockReturnValue(false);
    lock(true);
    at.querySelector<HTMLFieldSetElement>(".pp-fields")!.disabled = false;
    button.click();
    write.mockRestore();
  }
}
const CASES = [["page", "owner", "owner:: bob"], ["page", "add", "reviewer:: eva"], ["block", "owner", "owner:: bob"], ["block", "add", "reviewer:: eva"]] as const;
const kept = (what: "owner" | "add", at: Document = document) => what === "owner" ? owner(at)?.value : at.querySelector<HTMLInputElement>(".pp-add-value")?.value;

it.each(CASES)("closing Tine asks about a %s's refused %s, and Go back keeps it in the panel", async (kind, what, text) => {
  hold(kind, what);
  expect(await safeClose.prepare()).toBe("rejected");
  expect(confirm.mock.calls[0][0]).toContain("P — Not saved");
  expect(kept(what)).toBe(what === "owner" ? "bob" : "eva");
  expect((await readUnsavedReport()).entries.map((e) => [e.name, e.refused])).toEqual([["P", [text]]]);
  expect(await flushAllUnsettled(true)).toEqual({ kind: "stuck", files: ["pages/P.md"] });
});

it("a panel with nothing refused, or whose value was written later, lets Tine close", async () => {
  openPageProps("P", 20, 20);
  expect(await flushAllUnsettled(false)).toBeNull();
  closePageProps();
  hold("page", "owner");
  lock(false);
  click(".pp-done");
  expect(pagePropsPanel()).toBeNull();
  expect(await safeClose.prepare()).toBe("accepted");
  expect(confirm).not.toHaveBeenCalled();
  expect(disk.pre_block).toBe("owner:: bob");
});

it("a value the page header's writer refuses is not written: it stays, with the refusal's message", () => {
  const deep = `${">".repeat(400)} x`;
  setDoc("pages", doc.pages.findIndex((p) => p.name === "P"), "preBlock", deep);
  expect(setPageProperty("P", "alias", "Q")).toBe(false);
  expect(readPageProperty("P", "alias")).toBeNull();
  openPageProps("P", 20, 20);
  const alias = () => document.querySelector<HTMLInputElement>('.pp-input[placeholder="comma, separated"]')!;
  setToasts([]);
  type(alias(), "Q");
  alias().dispatchEvent(new Event("blur"));
  expect(alias().value).toBe("Q");
  expect(toasts().length).toBeGreaterThan(0);
  expect(doc.pages.find((p) => p.name === "P")!.preBlock).toBe(deep);
});

it("true means the page holds it: an unchanged value is written, a read-only or missing page refuses", () => {
  expect(setPageProperty("P", "owner", "ann")).toBe(true);
  expect(setPageProperty("Missing", "owner", "ann")).toBe(false);
  lock(true);
  expect(setPageProperty("P", "owner", "ann")).toBe(false);
});

it.each(["Back", "Done"])("on a touch layout %s asks when the page takes no write: stay keeps the value, discard closes the panel", async (way) => {
  const width = window.innerWidth;
  window.innerWidth = 390;
  cleanups.push(() => { window.innerWidth = width; });
  const before = structuredClone(disk);
  hold("page", "owner");
  const go = () => { if (way === "Back") dismissTopTransient("back"); else click(".pp-done"); };
  go();
  await vi.waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
  expect(confirm.mock.calls[0]).toEqual(["P\nowner:: bob", { title: "Unsaved changes", okLabel: "Discard changes", cancelLabel: "Go back" }]);
  await Promise.resolve();
  expect(owner()?.value).toBe("bob");
  answer = true;
  await vi.waitFor(() => { go(); expect(confirm).toHaveBeenCalledTimes(2); });
  await vi.waitFor(() => expect(pagePropsPanel()).toBeNull());
  expect(readPageProperty("P", "owner")).toBe("ann");
  expect(disk).toEqual(before);
  expect(await flushAllUnsettled(false)).toBeNull();
});

it.each(CASES)("a second window closes over a %s's refused %s: the panel goes on in the main window with it", async (kind, what, text) => {
  const frames: HTMLIFrameElement[] = [];
  vi.spyOn(mainWindow, "open").mockImplementation(() => {
    const frame = document.createElement("iframe"); document.body.append(frame); frames.push(frame);
    const win = frame.contentWindow as Window; win.focus = () => {}; win.close = () => frame.remove();
    return win;
  });
  cleanups.push(installWorkspaceWindowShell((id, mount) => render(() => <WindowContext.Provider value={id}><Show when={overlayWindowId() === id}><PageProps /></Show></WindowContext.Provider>, mount)));
  const id = openRouteInNewWindow({ kind: "page", name: "P", pageKind: "page" })!;
  await vi.waitFor(() => expect(windowById(id)).toBeTruthy());
  setActiveWindowId(id);
  const popup = windowById(id)!.document;
  hold(kind, what, popup);
  expect(kept(what, popup)).toBe(what === "owner" ? "bob" : "eva");
  expect(document.querySelector(".page-props-panel")).toBeNull();
  expect(disposeWorkspaceWindow(id, "native")).toBe(true);
  expect(kept(what)).toBe(what === "owner" ? "bob" : "eva");
  expect((await readUnsavedReport()).entries.map((e) => e.refused)).toEqual([[text]]);
  lock(false);
  click(".pp-done");
  expect(pagePropsPanel()).toBeNull();
});

it.each(["a second request", "a query row's late answer"])("%s asks before it replaces a panel that holds a refused value", async (from) => {
  let read!: (dto: unknown) => void;
  const late = from !== "a second request";
  if (late) vi.spyOn(backend(), "getPage").mockImplementation(() => new Promise((done) => { read = done as never; }));
  const request = late ? openPagePropertiesFromRow({ name: "Q", kind: "page" }, 5, 5) : undefined;
  hold("page", "owner");
  const other = { id: "pages/Q.md", rev: "q1", name: "Q", title: "Q", kind: "page", format: "md", pre_block: null, blocks: [] };
  if (late) { read(other); await request; } else openBlockProps("a", 5, 5);
  await vi.waitFor(() => expect(confirm).toHaveBeenCalledOnce());
  await Promise.resolve();
  expect(pagePropsPanel()?.scope).toEqual({ kind: "page", name: "P" });
  expect(owner()?.value).toBe("bob");
  answer = true;
  await vi.waitFor(() => { openBlockProps("a", 5, 5); expect(confirm).toHaveBeenCalledTimes(2); });
  await vi.waitFor(() => expect(pagePropsPanel()?.scope).toEqual({ kind: "block", id: "a" }));
  expect(readPageProperty("P", "owner")).toBe("ann");
});

it("another panel over one that can be written writes the typed value first", () => {
  openPageProps("P", 20, 20);
  type(owner()!, "bob");
  openBlockProps("a", 5, 5);
  expect(readPageProperty("P", "owner")).toBe("bob");
  expect(pagePropsPanel()?.scope).toEqual({ kind: "block", id: "a" });
  expect(confirm).not.toHaveBeenCalled();
});

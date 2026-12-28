// An open menu or panel does not move under the pointer, and has the keys. Where it stands needs a real layout:
// scripts/check-floating-boxes.mjs.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { ContextMenu } from "../actions/ContextMenu";
import { installKeybindings } from "../actions/keybindings";
import { focusableElements } from "../actions/focusableElements";
import { hasSelection, selectBlock } from "../actions";
import { clearTransientLayersForTest, overlayWindowId } from "../actions/transientLayers";
import { node, resetStore, setBlockProperty, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { PageProps } from "../render/PageProps";
import { initParser } from "../text/parse";
import { focusPane, focusedPaneId, installPaneFocusTracking, splitPane } from "../navigation/panes";
import { MAIN_WINDOW_ID, registerWindow, setActiveWindowId } from "../windowRealm";
import { FloatingBox } from "../actions/FloatingBox";
import { closeContextMenu, closePageProps, contextMenu, openBlockProps, openContextMenu, openPageContextMenu, pagePropsPanel, theme, toggleTheme, wideMode, documentMode, dimInactiveBlocks } from "../ui";
import { authorMarksHidden } from "../prefs/state";
import { codeWrapping } from "../codeDisplay";
import { closeUnsavedRecovery, openUnsavedRecovery } from "../unsavedRecovery";
import { registerCommands } from "../actions";
import { UnsavedRecovery } from "./UnsavedRecovery";

const quit = vi.hoisted(() => vi.fn());
vi.mock("../navigation/appQuit", () => ({ requestAppQuit: quit }));

let stop: (() => void)[] = [];
beforeAll(async () => { await initParser(); });
beforeEach(() => {
  loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, blocks: [
    { id: "a", raw: "Alpha", collapsed: false, children: [{ id: "c", raw: "Child", collapsed: false, children: [] }] },
  ] });
  for (const [i, name] of ["one", "two", "three"].entries()) setBlockProperty("a", name, String(i + 1));
  const host = document.body.appendChild(document.createElement("div"));
  stop = [render(() => <><input id="behind" /><button id="opener" /><ContextMenu /><PageProps /><UnsavedRecovery /></>, host), installKeybindings()];
});
afterEach(() => {
  closeContextMenu();
  closePageProps();
  closeUnsavedRecovery();
  stop.forEach((each) => each());
  clearTransientLayersForTest();
  resetStore();
  document.body.innerHTML = "";
});

const labels = () => [...document.querySelectorAll(".page-props-panel .pp-label")].map((el) => el.textContent);
const removeButton = (key: string) => document.querySelector<HTMLButtonElement>(`.pp-remove[title="Remove ${key}"]`)!;
const rows = () => [...document.querySelectorAll(".ctx-menu > *")].map((el) => el.textContent);
const settle = () => new Promise((resolve) => setTimeout(resolve));
/** A press at one spot of the window, as a browser sends it. */
const press = (el: Element, x = 400, y = 300) => {
  el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: x, clientY: y, pointerType: "mouse" }));
  el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, clientX: x, clientY: y, detail: 1 }));
};
const key = (target: Element, init: KeyboardEventInit) => {
  const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  return event;
};
const open = { menu: () => openContextMenu(10, 10, "a"), panel: () => openBlockProps("a", 10, 10) };
const shown = () => !!contextMenu() || !!pagePropsPanel();

it("a removed property leaves its row, empty, so no other row comes under the pointer", () => {
  open.panel();
  const before = labels();
  removeButton("two").click();
  expect(node("a").raw).toBe("Alpha\none:: 1\nthree:: 3");
  expect(labels()).toEqual(before);
  expect(removeButton("two").disabled).toBe(true);
  undo();
  expect(labels()).toEqual(before);
  expect(removeButton("two").disabled).toBe(false);
});

it("after Remove by keyboard the focus stays in that row", () => {
  open.panel();
  const button = removeButton("two");
  button.focus();
  button.click();
  expect(document.activeElement).toBe(button.closest(".pp-field")!.querySelector("input"));
});

it("the second press of a double-click does nothing when something else stands there now", () => {
  open.panel();
  press(removeButton("three"));
  press(removeButton("two"));
  expect(node("a").raw).toBe("Alpha\none:: 1\ntwo:: 2");
  press(removeButton("two"), 400, 200);
  expect(node("a").raw).toBe("Alpha\none:: 1");
});

it("an open block menu keeps the rows it opened with", () => {
  setBlockProperty("a", "template", "t");
  open.menu();
  const before = rows();
  undo();
  expect(node("a").raw).not.toContain("template");
  expect(rows()).toEqual(before);
});

it.each(["menu", "panel"] as const)("no key pressed while a %s is open reaches the notes behind it", (what) => {
  const editor = document.getElementById("behind")!, before = node("a").raw;
  selectBlock("a");
  open[what]();
  for (const init of [{ key: "Delete" }, { key: "Backspace" }, { key: "z", ctrlKey: true }, { key: "x", ctrlKey: true }]) key(document.body, init);
  expect(node("a")?.raw).toBe(before);
  let reached = false;
  editor.addEventListener("keydown", () => { reached = true; });
  expect(key(editor, { key: "q" }).defaultPrevented).toBe(true);
  const typed = new InputEvent("beforeinput", { bubbles: true, cancelable: true, data: "q", inputType: "insertText" });
  editor.dispatchEvent(typed);
  expect(typed.defaultPrevented).toBe(true);
  expect(reached).toBe(false);
  key(document.body, { key: "Escape" });
  expect(shown()).toBe(false);
  expect(hasSelection()).toBe(true);
  expect(key(editor, { key: "q" }).defaultPrevented).toBe(false);
});

it.each(["menu", "panel"] as const)("Tab goes into an open %s and stays there; closing it gives the focus back", async (what) => {
  const opener = document.getElementById("opener")!;
  opener.focus();
  open[what]();
  key(opener, { key: "Tab" });
  const inside = () => !!document.activeElement!.closest(".floating-veil");
  expect(inside()).toBe(true);
  for (let i = 0; i < 80; i += 1) { key(document.activeElement!, { key: "Tab", shiftKey: i > 50 }); expect(inside()).toBe(true); }
  key(document.activeElement!, { key: "Escape" });
  await settle();
  expect(shown()).toBe(false);
  expect(document.activeElement).toBe(opener);
});

it("Escape closes an open submenu, then the menu", () => {
  open.menu();
  const row = document.querySelector<HTMLElement>(".ctx-submenu")!, list = row.querySelector(".ctx-submenu-menu")!;
  expect(list.hasAttribute("data-open")).toBe(false);
  row.click();
  expect(list.hasAttribute("data-open")).toBe(true);
  key(document.body, { key: "Escape" });
  expect(list.hasAttribute("data-open")).toBe(false);
  expect(contextMenu()).toBeTruthy();
  key(document.body, { key: "Escape" });
  expect(contextMenu()).toBeFalsy();
});

it("Ctrl+C copies the chosen blocks while their menu is open", async () => {
  const written: string[] = [];
  const keep = (text: string) => { written.push(text); return Promise.resolve(); };
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText: keep, write: () => keep("items") } }));
  selectBlock("a");
  open.menu();
  key(document.activeElement!, { key: "c", ctrlKey: true });
  await vi.waitFor(() => expect(written.length).toBeGreaterThan(0));
  expect(contextMenu()).toBeTruthy();
  vi.unstubAllGlobals();
});

it("Ctrl+Z in the panel takes back what the panel did, and nothing older", () => {
  open.panel();
  key(document.activeElement!, { key: "z", ctrlKey: true });
  expect(node("a").raw).toBe("Alpha\none:: 1\ntwo:: 2\nthree:: 3");
  removeButton("two").click();
  key(document.activeElement!, { key: "z", ctrlKey: true });
  expect(node("a").raw).toBe("Alpha\none:: 1\ntwo:: 2\nthree:: 3");
  key(document.activeElement!, { key: "z", ctrlKey: true });
  expect(node("a").raw).toBe("Alpha\none:: 1\ntwo:: 2\nthree:: 3");
  expect(shown()).toBe(true);
});

it("a dialog opened over an open panel lies on top of it, and Escape closes the dialog", () => {
  open.panel();
  openUnsavedRecovery();
  const dialog = document.querySelector(".unsaved-recovery-panel")!, panel = document.querySelector(".page-props-panel")!;
  expect(panel.compareDocumentPosition(dialog) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const layer = (el: Element) => getComputedStyle(el.closest(".floating-veil")!).zIndex;
  expect(layer(dialog)).toBe(layer(panel));
  expect(dialog.contains(document.activeElement)).toBe(true);
  key(document.activeElement!, { key: "Escape" });
  expect(document.querySelector(".unsaved-recovery-panel")).toBeNull();
  expect(shown()).toBe(true);
});

it("the page's rename field keeps the keys, and Escape closes only the field", () => {
  const before = node("a").raw;
  openPageContextMenu(10, 10, "P", "page", true);
  document.querySelector<HTMLElement>('[data-page-action-id="rename-page"]')!.click();
  key(document.body, { key: "z", ctrlKey: true });
  expect(node("a").raw).toBe(before);
  const field = document.querySelector<HTMLInputElement>(".ctx-rename-name")!;
  field.focus();
  key(field, { key: "Tab" });
  expect(document.activeElement!.closest(".floating-box")).toBeTruthy();
  key(field, { key: "Escape" });
  expect(document.querySelector(".ctx-rename-name")).toBeNull();
  expect(contextMenu()).toBeTruthy();
});

it("an open box has the focus, so what an input method writes cannot reach an editor behind it, or one drawn later", () => {
  const editor = document.body.appendChild(document.createElement("textarea"));
  editor.focus();
  open.menu();
  expect(document.activeElement!.closest(".floating-box")).toBeTruthy();
  editor.focus();
  key(editor, { key: "Process", keyCode: 229 });
  expect(document.activeElement!.closest(".floating-box")).toBeTruthy();
  const typed = new InputEvent("beforeinput", { bubbles: true, cancelable: true, data: "q", inputType: "insertText" });
  editor.dispatchEvent(typed);
  expect(typed.defaultPrevented).toBe(true);
  const before = node("a").raw;
  key(editor, { key: "z", ctrlKey: true });
  expect(node("a").raw).toBe(before);
});

it("Enter on a button works after a stray press that never became a click", () => {
  open.panel();
  const down = (el: Element) => el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 400, clientY: 300, pointerType: "mouse" }));
  down(removeButton("one"));
  down(removeButton("two"));
  removeButton("one").click();
  expect(node("a").raw).not.toContain("one::");
});

it("the second press of a double-click on what opened a box leaves the box open", () => {
  const opener = document.getElementById("opener")!;
  opener.addEventListener("click", () => openBlockProps("a", 700, 700));
  press(opener);
  expect(shown()).toBe(true);
  press(document.querySelector(".floating-veil")!);
  expect(shown()).toBe(true);
  press(document.querySelector(".floating-veil")!, 90, 90);
  expect(shown()).toBe(false);
});

it("a press counts again once the box the first press opened is gone", () => {
  const opener = document.getElementById("opener")!;
  opener.addEventListener("click", () => openBlockProps("a", 700, 700));
  press(opener);
  key(document.activeElement!, { key: "Escape" });
  expect(shown()).toBe(false);
  press(opener);
  expect(shown()).toBe(true);
});

const typed = (type: "keydown" | "keypress" | "keyup", target: Element, name: string, repeat = false) => {
  const event = new KeyboardEvent(type, { key: name, repeat, bubbles: true, cancelable: true });
  target.dispatchEvent(event);
  return event.defaultPrevented;
};
/** What is left of a key after its box closed, as it reaches the control that has the focus then. */
const rest = (name: string) => [typed("keydown", document.activeElement!, name, true), typed("keypress", document.activeElement!, name),
  typed("keyup", document.activeElement!, name)];

it.each(["Enter", " "])("a box that closes while %j is down takes the rest of that key with it", async (name) => {
  const opener = document.getElementById("opener")!;
  opener.focus();
  open.panel();
  typed("keydown", document.activeElement!, name);
  await settle(); // as after a field that saved first
  closePageProps();
  await settle();
  expect(document.activeElement).toBe(opener);
  expect(rest(name)).toEqual([true, true, true]);
  expect(typed("keydown", opener, name)).toBe(false); // pressed anew
  expect(typed("keypress", opener, name)).toBe(false);
});

/** Another key, pressed and released while the first one stays down. */
const tapShift = () => { typed("keydown", document.activeElement!, "Shift"); typed("keyup", document.activeElement!, "Shift"); };

it("Shift tapped while Enter stays down does not bring Enter back to life", async () => {
  const opener = document.getElementById("opener")!;
  opener.focus();
  open.panel();
  typed("keydown", document.activeElement!, "Enter");
  tapShift();
  closePageProps();
  await settle();
  expect(rest("Enter")).toEqual([true, true, true]);
});

it("a selection handed to the editor on a repeat, after another key, takes the rest of that Delete", () => {
  const hand = vi.fn((hold: () => void) => { hold(); return true; });
  registerCommands("render", { "render/open-selection": hand });
  const body = document.body;
  key(body, { key: "Delete", ctrlKey: true }); // nothing takes it
  tapShift();
  key(body, { key: "Delete", repeat: true }); // Ctrl is up: the selection opens in its editor
  expect(hand).toHaveBeenCalledTimes(1);
  const editor = body.appendChild(document.createElement("textarea")), reached = vi.fn();
  editor.addEventListener("keydown", reached);
  tapShift();
  expect(typed("keydown", editor, "Delete", true)).toBe(true);
  expect(reached.mock.calls.filter(([event]) => event.key === "Delete")).toEqual([]);
  typed("keyup", editor, "Delete");
  expect(typed("keydown", editor, "Delete")).toBe(false); // pressed anew
});

it("a key released before its box closes, and a key of another kind, are left alone", async () => {
  open.panel();
  typed("keydown", document.activeElement!, "Enter");
  typed("keyup", document.activeElement!, "Enter");
  closePageProps();
  await settle();
  expect(typed("keydown", document.body, "Enter")).toBe(false); // pressed anew
  expect(typed("keypress", document.body, "Enter")).toBe(false);
  open.panel();
  typed("keydown", document.activeElement!, "x");
  closePageProps();
  await settle();
  expect(typed("keydown", document.body, "x", true)).toBe(false);
});

it("Enter in a field that closes its panel is spent on that", () => {
  open.panel();
  const field = document.querySelector<HTMLInputElement>(".pp-input")!;
  field.focus();
  expect(typed("keydown", field, "Enter")).toBe(true);
  expect(shown()).toBe(false);
});

it("a right press beside an open editor leaves the caret in it", () => {
  const editor = document.body.appendChild(document.createElement("textarea"));
  editor.className = "block-editor";
  editor.focus();
  const down = (el: Element, button: number) => {
    const event = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button });
    el.dispatchEvent(event);
    return event.defaultPrevented;
  };
  expect(down(document.getElementById("opener")!, 2)).toBe(true);
  expect(down(document.getElementById("opener")!, 0)).toBe(false);
  expect(down(editor, 2)).toBe(false);
});

it("a press in a box leaves the focused pane as it is", () => {
  const pane = splitPane("main", "row")!;
  focusPane(pane);
  stop.push(installPaneFocusTracking());
  open.panel();
  removeButton("one").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 20, clientY: 20 }));
  expect(focusedPaneId()).toBe(pane);
});

it("a box opened inside a pane does not keep the app's dialogs in that window; one of the app does", () => {
  const frame = document.body.appendChild(document.createElement("iframe"));
  stop.push(registerWindow("second", frame.contentWindow!), () => setActiveWindowId(MAIN_WINDOW_ID));
  const pane = document.body.appendChild(document.createElement("div"));
  pane.dataset.paneId = "main";
  const close = render(() => <FloatingBox id="in-pane" veilClass={null} at={{ x: 10, y: 10 }} class="x" dismiss={() => {}}><button /></FloatingBox>, pane);
  setActiveWindowId("second");
  expect(overlayWindowId()).toBe("second");
  setActiveWindowId(MAIN_WINDOW_ID);
  close();
  open.menu();
  setActiveWindowId("second");
  expect(overlayWindowId()).toBe(MAIN_WINDOW_ID);
});

it.each(["menu", "panel"] as const)("Ctrl+Q quits while a %s is open", (what) => {
  quit.mockClear();
  open[what]();
  expect(key(document.activeElement!, { key: "q", ctrlKey: true }).defaultPrevented).toBe(true);
  expect(quit).toHaveBeenCalledOnce();
});

it.each(["menu", "panel"] as const)("a two-key command of the window works while a %s is open", (what) => {
  open[what]();
  const before = theme(), at = () => what === "menu" ? document.activeElement! : removeButton("one");
  at() instanceof HTMLElement && (at() as HTMLElement).focus();
  key(at(), { key: "t" });
  expect(key(at(), { key: "t" }).defaultPrevented).toBe(true);
  expect(theme()).not.toBe(before);
  expect(shown()).toBe(true);
  toggleTheme();
});

it.each([
  ["ui/toggle-wide-mode", wideMode], ["ui/toggle-document-mode", documentMode], ["ui/toggle-author-marks", authorMarksHidden],
  ["ui/toggle-dim-blocks", dimInactiveBlocks], ["ui/toggle-code-block-wrap", codeWrapping],
] as const)("%s only changes how the window shows, so it works over a box", (id, read) => {
  stop.pop()!();
  stop.push(installKeybindings({ [id]: "mod+shift+9" }));
  open.menu();
  const before = read();
  expect(key(document.activeElement!, { key: "9", ctrlKey: true, shiftKey: true }).defaultPrevented).toBe(true);
  expect(read()).toBe(!before);
  key(document.activeElement!, { key: "9", ctrlKey: true, shiftKey: true });
});

it("a command of the notes behind an open box stays quiet", () => {
  open.menu();
  const before = node("a")!.collapsed;
  key(document.activeElement!, { key: "t" });
  expect(key(document.activeElement!, { key: "o" }).defaultPrevented).toBe(false);
  expect(node("a")!.collapsed).toBe(before);
});

it("a letter that is a command of the window is only a letter in a field of a box", () => {
  stop.pop()!();
  stop.push(installKeybindings({ "ui/toggle-theme": "x" }));
  open.panel();
  const before = theme(), field = document.querySelector<HTMLInputElement>(".pp-add-key")!;
  field.focus();
  expect(key(field, { key: "x" }).defaultPrevented).toBe(false);
  expect(theme()).toBe(before);
  removeButton("one").focus();
  key(removeButton("one"), { key: "x" });
  expect(theme()).not.toBe(before);
  toggleTheme();
});

it("Tab reaches the heading of a closed disclosure, and nothing one cannot see", () => {
  const root = document.body.appendChild(document.createElement("div"));
  root.innerHTML = `<button id="1"></button><input type="file" style="display:none"><p style="display:none"><button></button></p>
    <span style="visibility:hidden"><button></button></span>
    <details><summary id="2"></summary><button></button><details open><summary></summary></details></details>
    <details open><summary id="3"></summary><button id="4"></button></details>`;
  expect(focusableElements(root).map((el) => el.id)).toEqual(["1", "2", "3", "4"]);
});

it("Tab inside a box is the browser's, and only at its ends goes round", () => {
  open.panel();
  const stops = focusableElements(document.querySelector<HTMLElement>(".page-props-panel")!);
  stops[1].focus();
  expect(key(stops[1], { key: "Tab" }).defaultPrevented).toBe(false);
  stops.at(-1)!.focus();
  expect(key(stops.at(-1)!, { key: "Tab" }).defaultPrevented).toBe(true);
  expect(document.activeElement).toBe(stops[0]);
  key(stops[0], { key: "Tab", shiftKey: true });
  expect(document.activeElement).toBe(stops.at(-1));
});

it("a box that moved in one window takes no press from a box in a window opened later", () => {
  const frame = document.body.appendChild(document.createElement("iframe")), later = frame.contentWindow! as Window & typeof globalThis;
  stop.push(registerWindow("second", later));
  const win = document.defaultView!, width = win.innerWidth;
  const clock = vi.spyOn(win.performance, "now").mockReturnValue(Date.now() + 1e9); // jsdom stamps events with the date
  open.menu();
  let left = 0;
  const moves = vi.spyOn(document.querySelector(".floating-box")!, "getBoundingClientRect").mockImplementation(() => ({ left: left += 50, right: left + 10, top: 0, bottom: 10, width: 10, height: 10, x: left, y: 0, toJSON() {} }));
  Object.assign(win, { innerWidth: 500 });
  win.dispatchEvent(new Event("resize"));
  Object.assign(win, { innerWidth: width });
  clock.mockRestore();
  expect(moves).toHaveBeenCalled();
  let clicks = 0;
  const box = later.document.body.appendChild(later.document.createElement("div"));
  box.className = "floating-veil";
  const button = box.appendChild(later.document.createElement("button"));
  button.addEventListener("click", () => { clicks += 1; });
  button.dispatchEvent(new later.PointerEvent("pointerdown", { bubbles: true, clientX: 90, clientY: 90 }));
  button.dispatchEvent(new later.MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
  expect(clicks).toBe(1);
});

/** The editing dock as app.css and the dock's owner leave it: the page, which fixed boxes are placed in, ends at
 *  `end`, and the keyboard leaves `seen` of the window in sight. */
function dockUp(seen: number) {
  const page = { end: innerHeight };
  document.documentElement.setAttribute("data-mobile-editing-dock", "");
  document.body.getBoundingClientRect = () => new DOMRect(0, 0, 390, page.end);
  vi.stubGlobal("visualViewport", Object.assign(new EventTarget(), { width: 390, height: seen, offsetTop: 0, offsetLeft: 0, scale: 1 }));
  stop.push(() => {
    document.documentElement.removeAttribute("data-mobile-editing-dock");
    document.documentElement.removeAttribute("style");
    delete (document.body as { getBoundingClientRect?: unknown }).getBoundingClientRect;
    vi.unstubAllGlobals();
  });
  return page;
}
const sheet = () => {
  stop.push(render(() => <FloatingBox id="sheet" keys={false} at="bottom" class="bottom-sheet" dismiss={() => {}}><button /></FloatingBox>,
    document.body.appendChild(document.createElement("div"))));
  return document.querySelector<HTMLElement>(".bottom-sheet")!;
};

it("a box is placed again from the page's new end, which moves after the window's own events", () => {
  const resized: (() => void)[] = [];
  const page = dockUp(448);
  vi.stubGlobal("ResizeObserver", class { constructor(callback: () => void) { resized.push(callback); } observe() {} disconnect() {} });
  const box = sheet();
  page.end = 440; // published a frame after the keyboard's resize; no window event follows
  resized.forEach((each) => each());
  expect(box.style.bottom).toBe("0px");
});

it("the gutter under the keyboard is not kept free a second time above the editing bar", () => {
  dockUp(448).end = 440;
  document.documentElement.style.setProperty("--system-inset-bottom", "34px");
  document.documentElement.style.setProperty("--overlay-inset-bottom", "0px"); // as app.css has it while the dock is up
  expect(sheet().style.bottom).toBe("0px");
});

// An open menu or panel does not move under the pointer, and has the keys. Where it stands needs a real layout:
// scripts/check-floating-boxes.mjs.
import { afterEach, beforeAll, beforeEach, expect, it } from "vitest";
import { render } from "solid-js/web";
import { ContextMenu } from "../actions/ContextMenu";
import { installKeybindings } from "../actions/keybindings";
import { hasSelection, selectBlock } from "../actions";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { node, resetStore, setBlockProperty, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { PageProps } from "../render/PageProps";
import { initParser } from "../text/parse";
import { closeContextMenu, closePageProps, contextMenu, openBlockProps, openContextMenu, pagePropsPanel } from "../ui";

let stop: (() => void)[] = [];
beforeAll(async () => { await initParser(); });
beforeEach(() => {
  loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, blocks: [
    { id: "a", raw: "Alpha", collapsed: false, children: [{ id: "c", raw: "Child", collapsed: false, children: [] }] },
  ] });
  for (const [i, name] of ["one", "two", "three"].entries()) setBlockProperty("a", name, String(i + 1));
  const host = document.body.appendChild(document.createElement("div"));
  stop = [render(() => <><input id="behind" /><button id="opener" /><ContextMenu /><PageProps /></>, host), installKeybindings()];
});
afterEach(() => {
  closeContextMenu();
  closePageProps();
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

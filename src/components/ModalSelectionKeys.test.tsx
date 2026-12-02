import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { cellSel, selectBlock, selectedIds } from "../actions";
import { node, pageByName, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { editingId, endEdit } from "../editorController";
import { installKeybindings } from "../keybindings";
import { bindOutlineSelection, createOutlineOwner } from "../outlineSelectionTarget";
import { initParser } from "../render/parse";
import { setCellSel } from "../sheet/selection";
import { closeSettings, openSettings } from "../ui";
import { registerWindow } from "../windowRealm";
import { Block } from "./Block";
import { RenameDialogFrame } from "./RenameDialogFrame";
import { Settings } from "./Settings";
import { ShareDialog } from "./ShareDialog";

const page = "Modal keys";
const cleanups: (() => void)[] = [];

beforeAll(() => initParser());
afterEach(() => {
  for (const cleanup of cleanups.splice(0).reverse()) cleanup();
  endEdit("page-navigation");
  closeSettings();
  window.getSelection()?.removeAllRanges();
  resetStore();
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

function install() {
  loadSingle({ name: page, kind: "page", title: page, id: "pages/Modal keys.md", rev: "r1", format: "md", pre_block: null,
    blocks: [{ id: "plain", raw: "selected block", children: [], collapsed: false },
      { id: "grid", raw: "Grid\ntine.view:: grid", collapsed: false, children: [
        { id: "row", raw: "", collapsed: false, children: [{ id: "cell", raw: "selected cell", collapsed: false, children: [] }] },
      ] }] });
  cleanups.push(installKeybindings());
}

function press(target: HTMLElement, key: string, ctrlKey = false) {
  return target.dispatchEvent(new KeyboardEvent("keydown", { key, ctrlKey, bubbles: true, cancelable: true }));
}

function showSettings() {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  cleanups.push(render(() => <Settings />, document.body));
  openSettings();
  const search = document.querySelector<HTMLInputElement>(".settings-search-input")!;
  search.focus();
  search.value = "theme";
  search.dispatchEvent(new InputEvent("input", { bubbles: true }));
  return search;
}

function showShare() {
  cleanups.push(render(() => <ShareDialog target={() => ({ page })} />, document.body));
  return document.querySelector<HTMLButtonElement>(".share-dialog .icon-btn")!;
}

it("keeps the selected block when Backspace is pressed on a Settings result", async () => {
  install();
  selectBlock("plain");
  showSettings();
  const result = await vi.waitFor(() => {
    const button = document.querySelector<HTMLButtonElement>(".settings-search-result");
    expect(button).not.toBeNull();
    return button!;
  });
  result.focus();
  expect(document.activeElement).toBe(result);
  press(result, "Backspace");
  expect(node("plain")?.raw).toBe("selected block");
  expect(selectedIds()).toEqual(["plain"]);
});

it("leaves Ctrl+A to the Settings search field", () => {
  install();
  selectBlock("plain");
  const search = showSettings();
  search.setSelectionRange(2, 2);
  expect(document.activeElement).toBe(search);
  // jsdom dispatches the event without performing the browser's Ctrl+A action.
  if (press(search, "a", true)) search.select();
  expect([search.selectionStart, search.selectionEnd]).toEqual([0, search.value.length]);
  expect(selectedIds()).toEqual(["plain"]);
});

it.each(["block", "cell"] as const)("keeps the %s selection and its text behind Share", async selection => {
  install();
  if (selection === "block") selectBlock("plain");
  else setCellSel({ kind: "cell", gridId: "grid", row: 0, col: 0, rowId: "row", columnId: "cell" });
  const selectedCell = cellSel();
  const button = showShare();
  await Promise.resolve();
  button.focus();
  expect(document.activeElement).toBe(button);

  const paste = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(paste, "clipboardData", { value: { getData: () => "pasted text" } });
  expect(button.dispatchEvent(paste)).toBe(true);
  expect(press(button, "x", true)).toBe(true);
  expect(press(button, "Delete")).toBe(true);
  expect(node("plain")?.raw).toBe("selected block");
  expect(node("cell")?.raw).toBe("selected cell");
  expect(selectedIds()).toEqual(selection === "block" ? ["plain"] : []);
  expect(cellSel()).toEqual(selectedCell);
});

it.each(["Select All", "rendered Delete"])("lets %s act in the window without the dialog", action => {
  install();
  const frame = document.createElement("iframe");
  document.body.append(frame);
  cleanups.push(registerWindow("modal-key-second-window", frame.contentWindow!));
  cleanups.push(render(() => <RenameDialogFrame id="remote-rename" label="Rename page" dismiss={() => undefined}>
    <button type="button">Cancel</button>
  </RenameDialogFrame>, frame.contentDocument!.body));

  const outline = document.createElement("div");
  document.body.append(outline);
  cleanups.push(render(() => {
    bindOutlineSelection(outline, createOutlineOwner({ surface: "main", scope: { roots: pageByName(page)!.roots } }));
    return <Block id="plain" />;
  }, outline));
  if (action === "Select All") {
    outline.click();
    expect(press(document.body, "a", true)).toBe(false);
    expect(selectedIds()).toEqual(["plain", "grid", "row", "cell"]);
  } else {
    const rendered = outline.querySelector("[data-rendered-block]")!;
    const walker = document.createTreeWalker(rendered, NodeFilter.SHOW_TEXT, {
      acceptNode: leaf => leaf.textContent?.includes("selected") ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP,
    });
    const leaf = walker.nextNode()!;
    window.getSelection()!.setBaseAndExtent(leaf, 0, leaf, 2);
    expect(press(document.body, "Delete")).toBe(false);
    expect(editingId()).toBe("plain");
    expect(node("plain").raw).toBe("selected block");
  }
});

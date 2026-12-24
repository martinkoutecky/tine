import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { For } from "solid-js";
import { EditorView } from "@codemirror/view";
import { Block } from "./BlockView";
import { MobileKeyboardToolbar, NATIVE_IME_EVENT, revealFocusedEditorAboveToolbar } from "../editor/MobileKeyboardToolbar";
import { SheetTable } from "../sheet/SheetTable";
import { DatePicker } from "../components/DatePicker";
import { initParser } from "../text/parse";
import { loadSingle } from "../document/workingSet";
import { node, loadedPage, resetStore } from "../document";
import { readSchedule } from "../document/edits/properties";
import { setDoc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { dispatchFocusedEditorCommand } from "../actions/editorCommandBridge";
import { installKeybindings } from "../actions/keybindings";
import { editorIn } from "../tests/editorDriver";
import { useEditorKind } from "../tests/editorKind";
import { closeDatePicker, datePicker, setWorkflow } from "../ui";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import * as caretRows from "../editor/caretRows";

vi.mock("../inputCapability", async original => ({
  ...await original<typeof import("../inputCapability")>(), touchPrimary: () => true,
}));

let dispose: (() => void) | undefined;
let uninstall: (() => void) | undefined;
beforeAll(() => initParser());
beforeEach(() => {
  uninstall = installKeybindings();
  setWorkflow("todo");
  Object.defineProperty(window, "visualViewport", { configurable: true, value: undefined });
});
afterEach(() => {
  dispose?.(); uninstall?.();
  closeDatePicker(); clearTransientLayersForTest(); endEdit("page-navigation"); resetStore();
  vi.restoreAllMocks(); document.body.innerHTML = "";
});

function mount(raw = "selected text") {
  loadSingle({ name: "Dock", title: "Dock", kind: "page", pre_block: null, blocks: [
    { id: "before", raw: "previous", collapsed: false, children: [] },
    { id: "task", raw, collapsed: false, children: [] },
  ] });
  startEditing("task", 0);
  const root = document.createElement("main"); root.className = "main-content"; document.body.append(root);
  dispose = render(() => <>
    <For each={loadedPage("Dock")?.roots ?? []}>{id => <Block id={id} />}</For>
    <MobileKeyboardToolbar /><DatePicker />
  </>, root);
  return root;
}
const tap = (label: string) => {
  const button = document.querySelector<HTMLButtonElement>(`[data-mobile-keyboard-toolbar] button[aria-label="${label}"]`)!;
  expect(button).not.toBeNull(); button.click();
};

it("keeps the hardware-keyboard dock for either editor and retires it after native IME hide", async () => {
  mount();
  await vi.waitFor(() => expect(document.documentElement.hasAttribute("data-mobile-editing-dock")).toBe(true));
  window.dispatchEvent(new CustomEvent(NATIVE_IME_EVENT, { detail: true }));
  expect(document.documentElement.hasAttribute("data-mobile-editing-dock")).toBe(true);
  window.dispatchEvent(new CustomEvent(NATIVE_IME_EVENT, { detail: false }));
  expect(document.documentElement.hasAttribute("data-mobile-editing-dock")).toBe(false);
  expect(document.activeElement).toBe(editorIn().element);
});

it("cycles TODO from the mounted dock and keyboard with the same caret delta", async () => {
  mount();
  const editor = editorIn(); editor.select(3);
  await Promise.resolve(); tap("TODO");
  await vi.waitFor(() => expect(editor.value()).toBe("TODO selected text"));
  expect(editor.selection()).toEqual([8, 8]);
  editor.keydown({ key: "Enter", ctrlKey: true });
  await vi.waitFor(() => expect(editor.value()).toBe("DOING selected text"));
  expect(editor.selection()).toEqual([9, 9]);
  expect(node("task").raw.split("\n")[0]).toBe("DOING selected text");
  expect(node("task").raw).toContain(":LOGBOOK:");
});

it("preserves the selected range through dock indent and outdent", async () => {
  mount();
  editorIn().select(2, 8, "backward"); await Promise.resolve();
  tap("Indent");
  await vi.waitFor(() => expect(node("task").parent).toBe("before"));
  expect(editorIn().selection()).toEqual([2, 8]); expect(editorIn().direction()).toBe("backward");
  tap("Outdent");
  await vi.waitFor(() => expect(node("task").parent).toBeNull());
  expect(editorIn().selection()).toEqual([2, 8]); expect(editorIn().direction()).toBe("backward");
});

// Old editor as well as CM6: a table cell reaches the dock's Indent through either.
describe.each(["textarea", "cm6"] as const)("%s editor in a table", kind => {
  useEditorKind(kind);

  it("keeps a table title under the table when tapping Indent", async () => {
    loadSingle({ name: "Dock", title: "Dock", kind: "page", format: "md", pre_block: null, blocks: [
      { id: "table", raw: "Table\ntine.view:: table", collapsed: false, children: [
        { id: "before", raw: "First row", collapsed: false, children: [] },
        { id: "task", raw: "Second row", collapsed: false, children: [] },
      ] },
    ] });
    const root = document.createElement("main");
    document.body.append(root);
    dispose = render(() => <><SheetTable ownerId="table" rowSource="children" /><MobileKeyboardToolbar /></>, root);
    const title = await vi.waitFor(() => {
      const cell = root.querySelector('.sheet-cell[data-sheet-grid-id="table"][data-row="1"][data-col="0"]');
      expect(cell).not.toBeNull();
      return cell!;
    });
    title.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(editorIn().kind).toBe(kind));
    expect(editingId()).toBe("task");
    tap("Indent");
    expect(node("table").children).toEqual(["before", "task"]);
    expect(node("task").parent).toBe("table");
  });
});

it("uses one document timeline for keyboard and dock undo/redo across a structural edit", async () => {
  mount();
  editorIn().select(13); editorIn().type("!"); await Promise.resolve();
  tap("Indent");
  await vi.waitFor(() => expect(node("task").parent).toBe("before"));
  editorIn().keydown({ key: "z", ctrlKey: true });
  await vi.waitFor(() => expect(node("task").parent).toBeNull());
  expect(node("task").raw).toBe("selected text!");
  tap("Undo");
  await vi.waitFor(() => expect(node("task").raw).toBe("selected text"));
  expect(editingId()).toBe("task");
  tap("Redo");
  expect(node("task").raw).toBe("selected text!");
  editorIn().keydown({ key: "z", ctrlKey: true, shiftKey: true });
  await vi.waitFor(() => expect(node("task").parent).toBe("before"));
});

it("honors remapped history without retaining a private Mod+Z undo stack", async () => {
  uninstall?.(); uninstall = installKeybindings({ "editor/undo": "alt+shift+u", "editor/redo": "alt+shift+r" });
  mount(); editorIn().select(13); editorIn().type("!");
  editorIn().keydown({ key: "z", ctrlKey: true });
  expect(node("task").raw).toBe("selected text!");
  editorIn().keydown({ key: "U", altKey: true, shiftKey: true });
  await vi.waitFor(() => expect(node("task").raw).toBe("selected text"));
  editorIn().keydown({ key: "R", altKey: true, shiftKey: true });
  expect(node("task").raw).toBe("selected text!");
});

it("applies the dock planning picker to its mounted editor and restores focus", async () => {
  mount("TODO task"); await Promise.resolve(); tap("Date picker");
  expect(datePicker()?.blockId).toBe("task");
  document.querySelector<HTMLButtonElement>('[data-day="12"]')!.click();
  [...document.querySelectorAll<HTMLButtonElement>(".dp-btn")].find(button => button.textContent === "Done")!.click();
  await vi.waitFor(() => expect(readSchedule("task", "scheduled")?.d).toBe(12));
  expect(datePicker()).toBeNull();
  expect(document.activeElement).toBe(editorIn().element);
});

it("leaves three body lines below either editor's caret above the docked selection row", async () => {
  const root = mount(); await Promise.resolve();
  const editor = editorIn(); editor.selectByUser(0, 8);
  // jsdom has no layout. Supply each engine's caret measurement while retaining
  // the mounted editor's real toolbar/selection and registered CM6 source.
  root.scrollTop = 0;
  Object.defineProperty(root, "clientHeight", { value: 600 });
  vi.spyOn(root, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 300, 600));
  vi.spyOn(editor.element, "getBoundingClientRect").mockImplementation(() => new DOMRect(0, 470 - root.scrollTop, 300, 30));
  editor.element.style.setProperty("--ls-block-line-height", "26px");
  if (editor.kind === "cm6") {
    const view = EditorView.findFromDOM(editor.element)!;
    vi.spyOn(view, "coordsAtPos").mockImplementation(() => ({ left: 0, right: 1, top: 470 - root.scrollTop, bottom: 490 - root.scrollTop }));
  } else {
    vi.spyOn(caretRows, "textareaCaretRow").mockReturnValue({ top: 0, bottom: 20 });
  }
  vi.spyOn(root.querySelector<HTMLElement>("[data-mobile-selection-toolbar]")!, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 480, 300, 32));
  expect(revealFocusedEditorAboveToolbar(520)).toBe(true);
  expect(editor.element.getBoundingClientRect().top + 20).toBe(480 - 3 * 26);
  expect(revealFocusedEditorAboveToolbar(520)).toBe(false); // typing keeps the same selection-row clearance
});

it("refuses dock text commands after read-only replacement", async () => {
  mount(); await Promise.resolve();
  setDoc("pages", page => page.name === "Dock", "readOnly", true);
  dispatchFocusedEditorCommand("editor/cycle-todo");
  expect(node("task").raw).toBe("selected text");
});

it("keeps CM's native IME preedit out of dock text commands", async () => {
  mount(); const editor = editorIn(); await Promise.resolve();
  // CM owns a native contenteditable composition; the textarea's mobile
  // command adapter does not expose that guard.
  if (editor.kind !== "cm6") return;
  editor.compositionStart(); dispatchFocusedEditorCommand("editor/cycle-todo");
  expect(node("task").raw).toBe("selected text");
  editor.compositionEnd();
});

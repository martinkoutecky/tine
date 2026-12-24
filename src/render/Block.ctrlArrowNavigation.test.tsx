import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { startEditing, endEdit, editingId } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { readSchedule } from "../document/edits/properties";
import { selectBlock, selectedIds } from "../actions";
import { loadSingle } from "../document/workingSet";
import { closeDatePicker, datePicker } from "../ui";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { installKeybindings } from "../actions/keybindings";
import { Block } from "./BlockView";
import { DatePicker } from "../components/DatePicker";
import { useEditorKind } from "../tests/editorKind";

// GH #986: Logseq binds Ctrl+P / Ctrl+N beside Up / Down (editor, autocomplete, date picker).
beforeAll(() => initParser());
let dispose = () => {};
let keys = () => {};
afterEach(() => {
  dispose(); keys(); installKeybindings()(); // the defaults again: bindings outlive their listener
  closeDatePicker(); endEdit("page-navigation"); resetStore(); clearTransientLayersForTest();
  document.body.innerHTML = ""; vi.restoreAllMocks();
});

const UP = { key: "p", code: "KeyP", ctrlKey: true } as const;
const DOWN = { key: "n", code: "KeyN", ctrlKey: true } as const;
const press = (init: KeyboardEventInit) =>
  document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));

function mountPage(raws: string[], editing: number, caret: number) {
  loadSingle({ name: "P", kind: "page", title: "P", format: "md", pre_block: null,
    blocks: raws.map((raw, i) => ({ id: `b${i}`, raw, collapsed: false, children: [] })) });
  startEditing(`b${editing}`, caret);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <><For each={loadedPage("P")?.roots ?? []}>{(id) => <Block id={id} />}</For><DatePicker /></>, root);
  return root;
}

describe("Ctrl+P / Ctrl+N move between blocks like Up / Down (GH #986)", () => {
  it("leaves a single-line block for the previous and the next one", () => {
    const root = mountPage(["foo", "bar"], 1, 0);
    let editor = editorIn(root);
    editor.select(0, 0);
    expect(editor.keydown(UP).defaultPrevented).toBe(true);
    editor = editorIn(root);
    expect(editor.value()).toBe("foo");
    expect(editor.keydown(DOWN).defaultPrevented).toBe(true);
    expect(editorIn(root).value()).toBe("bar");
  });

  it("stays inside a multi-line block until its first or last line, as Up / Down do", () => {
    const root = mountPage(["above", "one\ntwo", "below"], 1, 5);
    let editor = editorIn(root);
    editor.select(5, 5); // on the last line: Ctrl+P must not leave (the caret moves up a line instead)
    editor.keydown(UP);
    expect(editorIn(root).value()).toBe("one\ntwo");
    editor.select(1, 1); // first line: Ctrl+P leaves upward
    editor.keydown(UP);
    expect(editorIn(root).value()).toBe("above");
    editor = editorIn(root);
    editor.select(5, 5);
    editor.keydown(DOWN);
    expect(editorIn(root).value()).toBe("one\ntwo");
    editor = editorIn(root);
    editor.select(5, 5); // last line: Ctrl+N leaves downward
    editor.keydown(DOWN);
    expect(editorIn(root).value()).toBe("below");
  });

  it("does not take Ctrl+Shift+P, Cmd+P or Alt chords", () => {
    const root = mountPage(["foo", "bar"], 1, 0);
    const editor = editorIn(root);
    editor.select(0, 0);
    for (const extra of [{ shiftKey: true }, { metaKey: true }, { altKey: true }]) {
      editor.keydown({ ...UP, ...extra });
      expect(editorIn(root).value()).toBe("bar");
    }
  });

  it("moves the autocomplete highlight", async () => {
    const root = mountPage(["x"], 0, 0);
    const editor = editorIn(root);
    editor.focus(); editor.input("/", 1, { inputType: "insertText" });
    await vi.waitFor(() => expect(document.querySelectorAll(".ac-item").length).toBeGreaterThan(2));
    const active = () => [...document.querySelectorAll(".ac-item")].findIndex(el => el.classList.contains("active"));
    expect(active()).toBe(0);
    editor.keydown(DOWN);
    expect(active()).toBe(1);
    editor.keydown(DOWN);
    expect(active()).toBe(2);
    editor.keydown(UP);
    expect(active()).toBe(1);
    expect(editorIn(root).value()).toBe("/"); // the popup took the keys; no block navigation
  });

  it("moves the date picker by a week", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const root = mountPage(["TODO Task /scheduled\nSCHEDULED: <2026-12-10 Thu>"], 0, 19);
    const editor = editorIn(root);
    editor.focus(); editor.input("TODO Task /scheduled\nSCHEDULED: <2026-12-10 Thu>", 19, { inputType: "insertText" });
    await vi.waitFor(() => expect([...document.querySelectorAll(".ac-label")].some(el => el.textContent === "Scheduled")).toBe(true));
    [...document.querySelectorAll<HTMLElement>(".ac-item")].find(el => el.querySelector(".ac-label")?.textContent === "Scheduled")!
      .dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(document.activeElement?.closest(".date-picker")).not.toBeNull());
    press(DOWN);
    await Promise.resolve();
    press(DOWN);
    await Promise.resolve();
    press(UP);
    await Promise.resolve();
    press({ key: "Enter" });
    expect(readSchedule("b0", "scheduled")).toMatchObject({ y: 2026, m: 11, d: 17 });
    expect(datePicker()).toBeNull();
    expect(editingId()).toBe("b0");
  });

  it("moves the block selection", () => {
    loadSingle({ name: "P", kind: "page", title: "P", format: "md", pre_block: null,
      blocks: ["a", "b", "c"].map(id => ({ id, raw: id, collapsed: false, children: [] })) });
    const root = document.createElement("div"); document.body.append(root);
    dispose = render(() => <For each={loadedPage("P")?.roots ?? []}>{(id) => <Block id={id} />}</For>, root);
    keys = installKeybindings();
    selectBlock("b");
    document.body.dispatchEvent(new KeyboardEvent("keydown", { ...DOWN, bubbles: true, cancelable: true }));
    expect(selectedIds()).toEqual(["c"]);
    document.body.dispatchEvent(new KeyboardEvent("keydown", { ...UP, bubbles: true, cancelable: true }));
    document.body.dispatchEvent(new KeyboardEvent("keydown", { ...UP, bubbles: true, cancelable: true }));
    expect(selectedIds()).toEqual(["a"]);
  });
  // Merge review of the develop merge, round 2.
  it("leaves IME key events alone (legacy keyCode 229, isComposing)", () => {
    const root = mountPage(["foo", "bar"], 1, 0);
    const editor = editorIn(root);
    editor.select(0, 0);
    for (const extra of [{ keyCode: 229 }, { isComposing: true }]) {
      for (const chord of [UP, DOWN]) {
        const event = editor.keydown({ ...chord, ...extra });
        expect(editingId()).toBe("b1");
        expect(event.defaultPrevented).toBe(false);
      }
    }
  });

  // Old editor: CodeMirror handles composition itself; this is the text box's own key handler.
  describe("old editor", () => {
    useEditorKind("textarea");
    it("does not move a textarea selection while composing", () => {
      const root = mountPage(["a\nb\nc"], 0, 2);
      const editor = editorIn(root);
      editor.select(2, 3);
      editor.keydown({ ...UP, isComposing: true });
      editor.keydown({ ...DOWN, isComposing: true });
      expect(editor.selection()).toEqual([2, 3]);
    });
  });

  it.each([[UP, "editor/bold", "**bar**"], [DOWN, "editor/italics", "*bar*"]] as const)("lets %o bound to %s keep working", (chord, command, expected) => {
    keys = installKeybindings({ [command]: "ctrl+" + chord.key });
    const root = mountPage(["foo", "bar"], 1, 0);
    const editor = editorIn(root);
    editor.select(0, 3);
    editor.keydown(chord);
    expect(editorIn(root).value()).toBe(expected);
    expect(editingId()).toBe("b1");
  });

  it("reveals a fence at the body edge as Up / Down do", () => {
    const prefix = "pref\n```js\n", body = "one\ntwo", suffix = "\n```\nafter";
    const raw = prefix + body + suffix;
    const root = mountPage([raw], 0, prefix.length);
    const editor = editorIn(root);
    expect(editor.value()).toBe(body);
    editor.select(0, 0);
    expect(editor.keydown(UP).defaultPrevented).toBe(true);
    expect(editorIn(root).value()).toBe(raw);
    expect(editorIn(root).selection()[0]).toBe(prefix.length - 1);
    expect(editingId()).toBe("b0");

    resetStore(); dispose(); document.body.innerHTML = "";
    const again = mountPage([raw], 0, prefix.length);
    const down = editorIn(again);
    down.select(body.length, body.length);
    expect(down.keydown(DOWN).defaultPrevented).toBe(true);
    expect(editorIn(again).value()).toBe(raw);
    expect(editorIn(again).selection()[0]).toBe(prefix.length + body.length + 1);
  });

  // Old editor: CodeMirror's keymap collapses a selection itself.
  describe("old editor", () => {
    useEditorKind("textarea");
    it("collapses a textarea selection to the arrow key's endpoint off macOS", () => {
      const root = mountPage(["a\nb\nc"], 0, 2);
      const editor = editorIn(root);
      editor.select(2, 3, "forward");
      expect(editor.keydown(UP).defaultPrevented).toBe(true);
      expect(editor.selection()).toEqual([2, 2]);
      editor.select(2, 3, "backward");
      expect(editor.keydown(DOWN).defaultPrevented).toBe(true);
      expect(editor.selection()).toEqual([3, 3]);
    });
  });
});

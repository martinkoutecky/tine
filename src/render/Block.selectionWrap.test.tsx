import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { editingId, startEditing } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { initParser } from "../text/parse";
import { loadedPage, resetStore, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { BlockDto } from "../types";
import {
  clearTransientLayersForTest,
  dismissTopTransient,
  registerTransientLayer,
} from "../actions/transientLayers";
import { Block } from "./BlockView";
import { Editor } from "../editor/ClassicBlockEditor";
import { editorIn, editorsIn, type EditorDriver } from "../tests/editorDriver";
import { useEditorKind } from "../tests/editorKind";

beforeAll(() => initParser());

afterEach(() => {
  clearTransientLayersForTest();
  installKeybindings()();
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

function mountEditor(raw = "before selected after", format: "md" | "org" = "md") {
  const block: BlockDto = { id: "selection-wrap", raw, collapsed: false, children: [] };
  loadSingle({ name: "Wrap", kind: "page", title: "Wrap", pre_block: null, blocks: [block], format });
  startEditing(block.id, 0);
  const mounted = mount(() => (
    <For each={loadedPage("Wrap")?.roots ?? []}>{(id) => <Block id={id} />}</For>
  ));
  return { ...mounted, editor: editorIn(mounted.root) };
}

describe("selection wrapping with Alt-modified literal delimiters (GH #83)", () => {
  it("wraps twice with a literal Alt+[ and opens page completion", async () => {
    const { editor, dispose } = mountEditor();
    try {
      editor.select(7, 15);

      const first = editor.keydown({ key: "[", code: "BracketLeft", altKey: true });
      expect(first.defaultPrevented).toBe(true);
      expect(editor.value()).toBe("before [selected] after");
      await vi.waitFor(() =>
        expect(editor.selection()).toEqual([8, 16])
      );

      const second = editor.keydown({ key: "[", code: "BracketLeft", altKey: true });
      expect(second.defaultPrevented).toBe(true);
      expect(editor.value()).toBe("before [[selected]] after");
      await vi.waitFor(() =>
        expect(editor.selection()).toEqual([17, 17])
      );
      await vi.waitFor(() => expect(document.body.querySelector(".autocomplete")).not.toBeNull());
    } finally {
      dispose();
    }
  });

  it("does not reinterpret a layout-produced non-delimiter by physical key code", () => {
    const { editor, dispose } = mountEditor();
    try {
      editor.select(7, 15);
      const event = editor.keydown({ key: "“", code: "BracketLeft", altKey: true });
      expect(event.defaultPrevented).toBe(false);
      expect(editor.value()).toBe("before selected after");
    } finally {
      dispose();
    }
  });

  it("gives an explicit Alt+[ editor binding precedence over incidental wrapping", () => {
    const disposeKeys = installKeybindings({ "editor/bold": "alt+[" });
    const { editor, dispose } = mountEditor("selected");
    try {
      editor.select(0, 8);
      const event = editor.keydown({ key: "[", code: "BracketLeft", altKey: true });
      expect(event.defaultPrevented).toBe(true);
      expect(editor.value()).toBe("**selected**");
    } finally {
      dispose();
      disposeKeys();
    }
  });
});

describe("selection toolbar actions (GH #142)", () => {
  it("toggles page-link and inline-code wrappers while retaining the selection", async () => {
    const { editor, dispose } = mountEditor("alpha beta");
    try {
      editor.selectByUser(0, 5);
      const pageLink = document.querySelector<HTMLButtonElement>('[data-selection-action="page-link"]');
      const inlineCode = document.querySelector<HTMLButtonElement>('[data-selection-action="inline-code"]');
      expect(pageLink).not.toBeNull();
      expect(inlineCode).not.toBeNull();

      pageLink!.click();
      await vi.waitFor(() => expect(editor.value()).toBe("[[alpha]] beta"));
      expect(editor.selection()).toEqual([2, 7]);
      pageLink!.click();
      await vi.waitFor(() => expect(editor.value()).toBe("alpha beta"));
      expect(editor.selection()).toEqual([0, 5]);

      inlineCode!.click();
      await vi.waitFor(() => expect(editor.value()).toBe("`alpha` beta"));
      expect(editor.selection()).toEqual([1, 6]);
    } finally {
      dispose();
    }
  });

  it("records a toolbar edit as one undoable editor change", async () => {
    const { editor, dispose } = mountEditor("alpha beta");
    try {
      editor.selectByUser(0, 5);
      document.querySelector<HTMLButtonElement>('[data-selection-action="inline-code"]')!.click();
      await vi.waitFor(() => expect(doc.byId["selection-wrap"].raw).toBe("`alpha` beta"));
      undo();
      expect(doc.byId["selection-wrap"].raw).toBe("alpha beta");
    } finally {
      dispose();
    }
  });

  it.each([
    ["md", "bold", "**"],
    ["md", "italic", "*"],
    ["md", "strikethrough", "~~"],
    ["md", "highlight", "=="],
    ["org", "bold", "*"],
    ["org", "italic", "/"],
    ["org", "strikethrough", "+"],
    ["org", "highlight", "^^"],
  ] as const)("applies %s %s from the toolbar without wrapping the trailing space", async (format, action, delimiter) => {
    const { editor, dispose } = mountEditor("before selected after", format);
    try {
      editor.focus();
      editor.selectByUser(7, 16, "backward");
      document.querySelector<HTMLButtonElement>(`[data-selection-action="${action}"]`)!.click();
      await vi.waitFor(() => expect(editor.value()).toBe(`before ${delimiter}selected${delimiter} after`));
      expect([...editor.selection(), editor.direction()]).toEqual([
        7 + delimiter.length,
        15 + delimiter.length,
        "backward",
      ]);
    } finally {
      dispose();
    }
  });
});

describe("selection formatting keyboard commands (GH #178)", () => {
  it.each([
    ["md", "b", false, "**"],
    ["md", "i", false, "*"],
    ["md", "s", true, "~~"],
    ["md", "h", true, "=="],
    ["org", "b", false, "*"],
    ["org", "i", false, "/"],
    ["org", "s", true, "+"],
    ["org", "h", true, "^^"],
  ] as const)("applies %s %s without moving the selected trailing space inside its delimiter", async (format, key, shiftKey, delimiter) => {
    const { editor, dispose } = mountEditor("before selected after", format);
    try {
      editor.focus();
      editor.select(7, 16, "backward");
      const event = editor.keydown({ key, code: `Key${key.toUpperCase()}`, ctrlKey: true, shiftKey });
      expect(event.defaultPrevented).toBe(true);
      await vi.waitFor(() => expect(editor.value()).toBe(`before ${delimiter}selected${delimiter} after`));
      expect([...editor.selection(), editor.direction()]).toEqual([
        7 + delimiter.length,
        15 + delimiter.length,
        "backward",
      ]);
      expect(doc.byId["selection-wrap"].raw).toBe(`before ${delimiter}selected${delimiter} after`);
    } finally {
      dispose();
    }
  });
});

function openSelectionOverflow(root: ParentNode, editor: EditorDriver, start: number, end: number) {
  editor.focus();
  editor.selectByUser(start, end);
  // The toolbar of the editor selected last lies over the others.
  const more = [...document.querySelectorAll<HTMLButtonElement>('.sel-toolbar-more')].at(-1);
  expect(more).toBeDefined();
  more!.click();
  expect(document.querySelector('.sel-toolbar-overflow')).not.toBeNull();
}

function registerLower(id: string) {
  let dismissals = 0;
  const unregister = registerTransientLayer({
    id,
    dismiss: () => { dismissals += 1; return true; },
  });
  return { unregister, dismissals: () => dismissals };
}

describe("selection toolbar overflow transient ownership", () => {
  it.each(["escape", "back"] as const)(
    "owns one %s rung without losing the live editor selection",
    async (reason) => {
      const lower = registerLower(`selection-overflow-lower-${reason}`);
      const { editor, root, dispose } = mountEditor("alpha beta gamma");
      try {
        openSelectionOverflow(root, editor, 6, 10);

        expect(dismissTopTransient(reason)).toBe(true);
        await vi.waitFor(() => expect(document.querySelector('.sel-toolbar-overflow')).toBeNull());
        expect(lower.dismissals()).toBe(0);
        expect(document.activeElement).toBe(editor.element);
        expect(editor.selection()).toEqual([6, 10]);
        expect(editor.value()).toBe("alpha beta gamma");
        expect(doc.byId["selection-wrap"].raw).toBe("alpha beta gamma");
        expect(editingId()).toBe("selection-wrap");

        expect(dismissTopTransient(reason)).toBe(true);
        expect(lower.dismissals()).toBe(1);
      } finally {
        lower.unregister();
        dispose();
      }
    },
  );

  it("drops a stale overflow when the selection empties and unregisters on unmount", async () => {
    const lower = registerLower("selection-overflow-cleanup-lower");
    const { editor, root, dispose } = mountEditor("alpha beta gamma");
    openSelectionOverflow(root, editor, 0, 5);

    editor.selectByUser(5, 5);
    await vi.waitFor(() => expect(document.querySelector('.sel-toolbar')).toBeNull());

    editor.selectByUser(6, 10);
    await vi.waitFor(() => expect(document.querySelector('.sel-toolbar')).not.toBeNull());
    expect(document.querySelector('.sel-toolbar-overflow')).toBeNull();
    expect(dismissTopTransient("escape")).toBe(true);
    expect(lower.dismissals()).toBe(1);

    openSelectionOverflow(root, editor, 6, 10);
    dispose();
    expect(dismissTopTransient("back")).toBe(true);
    expect(lower.dismissals()).toBe(2);
    lower.unregister();
  });

  it("keeps two directly mounted editors as independent overflow owners", async () => {
    const blocks: BlockDto[] = [
      { id: "selection-a", raw: "alpha one", collapsed: false, children: [] },
      { id: "selection-b", raw: "beta two", collapsed: false, children: [] },
    ];
    loadSingle({ name: "Wrap", kind: "page", title: "Wrap", pre_block: null, blocks });
    const lower = registerLower("selection-overflow-instances-lower");
    const mounted = mount(() => <><Editor id="selection-a" /><Editor id="selection-b" /></>);
    try {
      const editors = editorsIn(mounted.root);
      const wraps = editors.map(editor => editor.element.closest<HTMLElement>(".editor-wrap, .cm6-block-editor")!);
      openSelectionOverflow(wraps[0], editors[0], 0, 5);
      openSelectionOverflow(wraps[1], editors[1], 0, 4);
      expect(document.querySelectorAll('.sel-toolbar-overflow')).toHaveLength(2);

      expect(dismissTopTransient("escape")).toBe(true);
      await vi.waitFor(() => expect(document.querySelectorAll('.sel-toolbar-overflow')).toHaveLength(1));
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(editors[1].element);
      expect(editors[1].selection()).toEqual([0, 4]);

      expect(dismissTopTransient("back")).toBe(true);
      await vi.waitFor(() => expect(document.querySelectorAll('.sel-toolbar-overflow')).toHaveLength(0));
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(editors[0].element);
      expect(editors[0].selection()).toEqual([0, 5]);

      expect(dismissTopTransient("escape")).toBe(true);
      expect(lower.dismissals()).toBe(1);
    } finally {
      lower.unregister();
      mounted.dispose();
    }
  });
});

// GH #375 (master b5894baba): native WebView selection updates the textarea
// range without select/mouseup; the toolbar follows selectionchange.
// Old editor: only the text box reads its selection from DOM getters, which these replace.
describe("selected-text toolbar follows native selectionchange (GH #375)", () => {
  useEditorKind("textarea");
  it("tracks native selectionchange without a select or mouseup event", () => {
    const { editor, dispose } = mountEditor();
    const textarea = editor.element;
    try {
      editor.focus();
      let start = 7;
      let end = 15;
      // Avoid jsdom's synthetic setSelectionRange events.
      Object.defineProperty(textarea, "selectionStart", { configurable: true, get: () => start });
      Object.defineProperty(textarea, "selectionEnd", { configurable: true, get: () => end });
      document.dispatchEvent(new Event("selectionchange"));
      expect(document.querySelector(".sel-toolbar")).not.toBeNull();
      start = end;
      textarea.dispatchEvent(new Event("selectionchange"));
      expect(document.querySelector(".sel-toolbar")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("ignores selection changes owned by another focused control", () => {
    const { editor, dispose } = mountEditor();
    const textarea = editor.element;
    const other = document.createElement("textarea");
    document.body.append(other);
    try {
      other.focus();
      Object.defineProperty(textarea, "selectionStart", { configurable: true, get: () => 7 });
      Object.defineProperty(textarea, "selectionEnd", { configurable: true, get: () => 15 });
      document.dispatchEvent(new Event("selectionchange"));
      expect(document.querySelector(".sel-toolbar")).toBeNull();
    } finally {
      other.remove();
      dispose();
    }
  });
});

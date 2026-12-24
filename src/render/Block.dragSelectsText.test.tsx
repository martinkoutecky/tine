import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { closeInPageFind, openInPageFind } from "../inpageFind";
import type { PageDto } from "../types";
import { Block } from "./BlockView";

// Neither test environment has layout: both editors are told the same thing, one
// line whose character `n` starts at x = 10n.
vi.mock("../base/caretGeometry", async (original) => ({
  ...await original<typeof import("../base/caretGeometry")>(),
  textareaCaretPoints: (ta: { value: string }) =>
    Array.from({ length: ta.value.length + 1 }, (_, i) => ({ x: i * 10, y: 0 })),
}));

beforeAll(async () => {
  await initParser();
});

beforeEach(() => {
  vi.spyOn(EditorView.prototype, "posAtCoords").mockImplementation(function (this: EditorView, at) {
    return Math.max(0, Math.min(this.state.doc.length, Math.round(at.x / 10)));
  });
});

afterEach(() => {
  closeInPageFind({ restoreFocus: false });
  endEdit("page-navigation");
  resetStore();
  document.body.innerHTML = "";
  delete (document as Partial<Document>).elementFromPoint;
  vi.restoreAllMocks();
});

const page: PageDto = {
  name: "Drag text",
  kind: "page",
  title: "Drag text",
  pre_block: null,
  blocks: [{ id: "drag-text", raw: "Caret now", collapsed: false, children: [] }],
};

function mount() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(
    () => <For each={loadedPage(page.name)?.roots ?? []}>{(id) => <Block id={id} />}</For>,
    host,
  );
  return { host, dispose: () => { dispose(); host.remove(); } };
}

const mouse = (type: string, x: number) =>
  new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: 13 });

function selected(editor: EditorDriver): [number, number] {
  return editor.selection() as [number, number];
}

onBothEditors(() => {
  it("selects from the press to the pointer in the editor the press opened", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      const row = host.querySelector<HTMLElement>('[data-block-id="drag-text"]')!;
      // The press maps no rendered text here, so it anchors at the end of the block.
      row.querySelector(".block-content")!.dispatchEvent(mouse("mousedown", 90));
      (document as Document & { elementFromPoint: () => Element | null }).elementFromPoint = () => row;
      document.dispatchEvent(mouse("mousemove", 30));
      document.dispatchEvent(mouse("mousemove", 60));
      document.dispatchEvent(mouse("mouseup", 60));

      const editor = maybeEditorIn(host)!;
      expect(selected(editor)).toEqual([6, 9]);
      expect(editor.direction()).toBe("backward");
    } finally {
      dispose();
    }
  });

  it("keeps the editor it came from when Find is pressed again in its own bar", async () => {
    loadSingle(page);
    const { host, dispose } = mount();
    const bar = document.createElement("div");
    bar.className = "inpage-find-bar";
    const field = bar.appendChild(document.createElement("input"));
    try {
      startEditing("drag-text", 3);
      const editor = maybeEditorIn(host)!;
      openInPageFind();
      document.body.appendChild(bar);
      field.focus();
      openInPageFind();
      bar.remove();
      closeInPageFind();
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([3, 3]);
    } finally {
      dispose();
    }
  });

  it("puts the caret back on closing Find, also in an editor that was drawn again", async () => {
    loadSingle(page);
    const first = mount();
    // No occurrence is named, so whichever draws the block next shows its editor.
    startEditing("drag-text", 9);
    maybeEditorIn(first.host)!.select(3);

    openInPageFind();
    first.dispose();
    const second = mount();
    try {
      expect(editingId()).toBe("drag-text");
      closeInPageFind();
      await new Promise((resolve) => setTimeout(resolve, 0));

      const editor = maybeEditorIn(second.host)!;
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([3, 3]);
    } finally {
      second.dispose();
    }
  });
});

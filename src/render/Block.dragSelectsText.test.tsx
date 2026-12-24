import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { renderedClickOffset } from "./renderedSelection";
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
  blocks: [
    { id: "drag-text", raw: "Caret now", collapsed: false, children: [] },
    { id: "other-text", raw: "Elsewhere", collapsed: false, children: [] },
    { id: "code-text", raw: "```js\nabcdefgh\n```", collapsed: false, children: [] },
  ],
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

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
/** A plain press on a block's rendered text, which opens the editor in that occurrence. */
function press(host: HTMLElement, id: string) {
  const content = host.querySelector(`[data-block-id="${id}"] .block-content`)!;
  content.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
  content.dispatchEvent(mouse("mousedown", 90));
  // On the document: the editor has replaced the pressed text by now.
  document.dispatchEvent(mouse("mouseup", 90));
}

it("asks the pressed text's own window where the pointer is", () => {
  loadSingle(page);
  const { host, dispose } = mount();
  const popup = document.implementation.createHTMLDocument("popup");
  try {
    const content = host.querySelector<HTMLElement>('[data-block-id="drag-text"] .block-content')!;
    popup.body.appendChild(content);
    const walker = popup.createTreeWalker(content, 4 /* text */);
    let text = walker.nextNode() as Text;
    while (!text.data.startsWith("Caret")) text = walker.nextNode() as Text;
    (popup as unknown as { caretRangeFromPoint: () => Range }).caretRangeFromPoint = () => {
      const range = popup.createRange();
      range.setStart(text, 3);
      return range;
    };
    const event = mouse("mousedown", 30);
    content.dispatchEvent(event);
    expect(renderedClickOffset(content, "Caret now", "md", event)).toBe(3);
  } finally {
    dispose();
  }
});

onBothEditors(() => {
  it("leaves no selection when a drag returns to where it was pressed", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      const row = host.querySelector<HTMLElement>('[data-block-id="drag-text"]')!;
      row.querySelector(".block-content")!.dispatchEvent(mouse("mousedown", 90));
      (document as Document & { elementFromPoint: () => Element | null }).elementFromPoint = () => row;
      document.dispatchEvent(mouse("mousemove", 30));
      document.dispatchEvent(mouse("mousemove", 88));
      document.dispatchEvent(mouse("mouseup", 90));

      expect(selected(maybeEditorIn(host)!)).toEqual([9, 9]);
    } finally {
      dispose();
    }
  });

  it("gives a redrawn code editor the same body selection, in the same direction", async () => {
    loadSingle(page);
    const first = mount();
    startEditing("code-text", 6);
    maybeEditorIn(first.host)!.select(2, 4, "backward");
    openInPageFind();
    first.dispose();
    const second = mount();
    try {
      closeInPageFind();
      await settle();
      // The redrawn editor may show the fences; the same two characters are selected either way.
      const editor = maybeEditorIn(second.host)!;
      expect(editor.value().slice(...selected(editor))).toBe("cd");
      expect(editor.direction()).toBe("backward");
    } finally {
      second.dispose();
    }
  });

  it("counts a code selection in the body the editor shows, not in the fenced source", async () => {
    loadSingle(page);
    const { host, dispose } = mount();
    // Find is opened with the focus on a control that is gone by the time it closes.
    const control = document.body.appendChild(document.createElement("button"));
    try {
      startEditing("code-text", 6);
      const editor = maybeEditorIn(host)!;
      expect(editor.value()).toBe("abcdefgh");
      editor.select(2, 4, "backward");
      control.focus();
      openInPageFind();
      control.remove();
      closeInPageFind();
      await settle();
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([2, 4]);
      expect(editor.direction()).toBe("backward");
    } finally {
      dispose();
    }
  });

  it("stays in the copy the user went to while Find was open", async () => {
    loadSingle(page);
    const first = mount();
    const second = mount();
    try {
      press(first.host, "drag-text");
      maybeEditorIn(first.host)!.select(2);
      openInPageFind();
      press(second.host, "drag-text");
      maybeEditorIn(second.host)!.select(5);
      closeInPageFind();
      await settle();

      expect(maybeEditorIn(first.host)).toBeNull();
      const editor = maybeEditorIn(second.host)!;
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([5, 5]);
    } finally {
      first.dispose();
      second.dispose();
    }
  });

  it("keeps a caret the user moved in a redrawn editor", async () => {
    loadSingle(page);
    const first = mount();
    startEditing("drag-text", 3);
    openInPageFind();
    first.dispose();
    const second = mount();
    try {
      await settle();
      const editor = maybeEditorIn(second.host)!;
      editor.keydown({ key: "ArrowLeft" });
      editor.select(7);
      closeInPageFind();
      await settle();
      expect(selected(editor)).toEqual([7, 7]);
    } finally {
      second.dispose();
    }
  });

  it("opens the editor again when the whole row that was clicked is redrawn", async () => {
    loadSingle(page);
    const first = mount();
    press(first.host, "drag-text");
    maybeEditorIn(first.host)!.select(3);
    openInPageFind();
    first.dispose();
    const second = mount();
    try {
      closeInPageFind();
      await settle();
      const editor = maybeEditorIn(second.host)!;
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([3, 3]);
    } finally {
      second.dispose();
    }
  });

  it("keeps a newer caret after the user left the block and came back", async () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      press(host, "drag-text");
      maybeEditorIn(host)!.select(0, 5);
      openInPageFind();
      press(host, "other-text");
      press(host, "drag-text");
      maybeEditorIn(host, "drag-text")!.select(7);
      closeInPageFind();
      await settle();
      const editor = maybeEditorIn(host, "drag-text")!;
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([7, 7]);
    } finally {
      dispose();
    }
  });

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

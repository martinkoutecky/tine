import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorsIn, maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { insertOutlineAfter, loadedPage, resetStore, setRaw } from "../document";
import { clearSelection, selectedIds } from "../actions/selection";
import { replaceActiveInPageFindMatch } from "../inpageReplace";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { renderedClickOffset } from "./renderedSelection";
import { loadSingle } from "../document/workingSet";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "../inpageFind";
import type { PaneSnapshot } from "../navigation/router";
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
  setInPageFindQuery("");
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

const pageSnapshot: PaneSnapshot = { tabs: [{ history: [{ kind: "page", name: page.name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 };

const under = (element: Element) => {
  (document as Document & { elementFromPoint: () => Element | null }).elementFromPoint = () => element;
};
/** Press a block's rendered text near its end and hold; returns the row the pointer is over. */
function drag(host: HTMLElement, id: string) {
  const row = host.querySelector<HTMLElement>(`[data-block-id="${id}"]`)!;
  row.querySelector(".block-content")!.dispatchEvent(mouse("mousedown", 90));
  under(row);
  return row;
}
function replaceWithFind(word: string, by: string) {
  setInPageFindQuery(word);
  expect(inPageFindMatches().length).toBe(1);
  expect(replaceActiveInPageFindMatch(by).replaced).toBe(1);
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

  it("opens no editor on closing Find when the clicked row, drawn twice, was drawn again", async () => {
    loadSingle(page);
    const first = [mount(), mount()];
    press(first[0].host, "drag-text");
    maybeEditorIn(first[0].host)!.select(3);
    openInPageFind();
    first.forEach((view) => view.dispose());
    const second = [mount(), mount()];
    try {
      closeInPageFind();
      await settle();
      expect(editorsIn(document.body)).toEqual([]);
    } finally {
      second.forEach((view) => view.dispose());
    }
  });

  it("keeps the redrawn editor's own caret after Find replaced a word in its block", async () => {
    resetPaneLayoutToSingle(pageSnapshot);
    loadSingle(page);
    const first = mount();
    startEditing("drag-text", 9);
    maybeEditorIn(first.host)!.select(6, 9);
    openInPageFind();
    first.dispose();
    const second = mount();
    try {
      await settle();
      replaceWithFind("Caret", "A much longer word");
      await settle();
      const editor = maybeEditorIn(second.host)!;
      const kept = selected(editor);
      closeInPageFind();
      await settle();
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual(kept);
    } finally {
      second.dispose();
    }
  });

  it("opens no editor after Find replaced a word in a clicked row that was drawn again", async () => {
    resetPaneLayoutToSingle(pageSnapshot);
    loadSingle(page);
    const first = mount();
    press(first.host, "drag-text");
    maybeEditorIn(first.host)!.select(6, 9);
    openInPageFind();
    first.dispose();
    replaceWithFind("Caret", "A much longer word");
    const second = mount();
    try {
      closeInPageFind();
      await settle();
      expect(editorsIn(second.host)).toEqual([]);
    } finally {
      second.dispose();
    }
  });

  it("selects what the last move showed, wherever and over whatever the button is released", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      drag(host, "drag-text");
      document.dispatchEvent(mouse("mousemove", 30));
      // The selection moved the text under the pointer (markup shown): the same point is now another offset.
      vi.mocked(EditorView.prototype.posAtCoords).mockImplementation(() => 5 as never);
      document.dispatchEvent(mouse("mouseup", 30));
      expect(selected(maybeEditorIn(host)!)).toEqual([3, 9]);
    } finally {
      dispose();
    }
  });

  it("selects nothing on release over a row the last move did not reach", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      drag(host, "drag-text");
      document.dispatchEvent(mouse("mousemove", 30));
      under(host.querySelector('[data-block-id="other-text"]')!);
      document.dispatchEvent(mouse("mouseup", 10));
      expect(selectedIds()).toEqual([]);
      expect(selected(maybeEditorIn(host)!)).toEqual([3, 9]);
    } finally {
      dispose();
    }
  });

  it("leaves a block selection alone on release, also one cancelled or overtaken by a newcomer", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      const other = host.querySelector('[data-block-id="other-text"]')!;
      drag(host, "drag-text");
      under(other);
      document.dispatchEvent(mouse("mousemove", 30));
      expect(selectedIds()).toEqual(["drag-text", "other-text"]);
      clearSelection(); // Escape
      document.dispatchEvent(mouse("mouseup", 30));
      expect(selectedIds()).toEqual([]);

      drag(host, "drag-text");
      under(other);
      document.dispatchEvent(mouse("mousemove", 30));
      const arrived = insertOutlineAfter("drag-text", [{ raw: "Arrived", children: [] }])!;
      under(host.querySelector('[data-block-id="other-text"]')!);
      document.dispatchEvent(mouse("mouseup", 30));
      expect(selectedIds()).not.toContain(arrived);
    } finally {
      dispose();
    }
  });

  it("ends the drag when the block's text changes while the button is held", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      drag(host, "drag-text");
      document.dispatchEvent(mouse("mousemove", 30));
      const editor = maybeEditorIn(host)!;
      editor.type("X");
      const typed = selected(editor);
      document.dispatchEvent(mouse("mousemove", 10));
      document.dispatchEvent(mouse("mouseup", 10));
      expect(selected(editor)).toEqual(typed);
    } finally {
      dispose();
    }
  });

  it("ends a block drag when the pressed block's text changes while the button is held", () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      drag(host, "drag-text");
      under(host.querySelector('[data-block-id="other-text"]')!);
      document.dispatchEvent(mouse("mousemove", 30));
      setRaw("drag-text", "Synced");
      under(host.querySelector('[data-block-id="code-text"]')!);
      document.dispatchEvent(mouse("mousemove", 10));
      document.dispatchEvent(mouse("mouseup", 10));
      expect(selectedIds()).toEqual(["drag-text", "other-text"]);
    } finally {
      dispose();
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

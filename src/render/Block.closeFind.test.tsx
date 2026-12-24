import { afterEach, beforeAll, expect, it } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorsIn, maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { replaceActiveInPageFindMatch } from "../inpageReplace";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { loadSingle } from "../document/workingSet";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "../inpageFind";
import type { PaneSnapshot } from "../navigation/router";
import type { PageDto } from "../types";
import { Block } from "./BlockView";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  setInPageFindQuery("");
  closeInPageFind({ restoreFocus: false });
  endEdit("page-navigation");
  resetStore();
  document.body.innerHTML = "";
});

const page: PageDto = {
  name: "Find and editor",
  kind: "page",
  title: "Find and editor",
  pre_block: null,
  blocks: [
    { id: "first-text", raw: "Caret now", collapsed: false, children: [] },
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

function selected(editor: EditorDriver): [number, number] {
  return editor.selection() as [number, number];
}

const pageSnapshot: PaneSnapshot = { tabs: [{ history: [{ kind: "page", name: page.name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 };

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
  content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, buttons: 1 }));
  // On the document: the editor has replaced the pressed text by now.
  document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
}

onBothEditors(() => {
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
      press(first.host, "first-text");
      maybeEditorIn(first.host)!.select(2);
      openInPageFind();
      press(second.host, "first-text");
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
    startEditing("first-text", 3);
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
    press(first[0].host, "first-text");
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
    startEditing("first-text", 9);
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
    press(first.host, "first-text");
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

  it("keeps a newer caret after the user left the block and came back", async () => {
    loadSingle(page);
    const { host, dispose } = mount();
    try {
      press(host, "first-text");
      maybeEditorIn(host)!.select(0, 5);
      openInPageFind();
      press(host, "other-text");
      press(host, "first-text");
      maybeEditorIn(host, "first-text")!.select(7);
      closeInPageFind();
      await settle();
      const editor = maybeEditorIn(host, "first-text")!;
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([7, 7]);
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
      startEditing("first-text", 3);
      const editor = maybeEditorIn(host)!;
      openInPageFind();
      document.body.appendChild(bar);
      field.focus();
      openInPageFind();
      bar.remove();
      closeInPageFind();
      await settle();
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
    startEditing("first-text", 9);
    maybeEditorIn(first.host)!.select(3);

    openInPageFind();
    first.dispose();
    const second = mount();
    try {
      expect(editingId()).toBe("first-text");
      closeInPageFind();
      await settle();

      const editor = maybeEditorIn(second.host)!;
      expect(document.activeElement).toBe(editor.element);
      expect(selected(editor)).toEqual([3, 3]);
    } finally {
      second.dispose();
    }
  });
});

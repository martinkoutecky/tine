// A second or changed `id::` is refused (and the typed text kept) however it is
// entered: also from the code view, by closing the fence and writing on after it.
// An `id::` line inside the code is code. (Org reads a drawer after a code block
// as ordinary text, never as a second id.)
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { beforeAll, beforeEach, afterEach, describe, expect, it } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { startEditing, endEdit } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { dismissToast, setToasts, toasts } from "../toasts";
import type { BlockDto, PageDto } from "../types";
import { Block } from "./BlockView";
import { onBothEditors } from "../tests/editorKind";

beforeAll(async () => { await initParser(); });
let dispose = () => {};
// A refused commit throws to stop its caller; the editor reports it itself.
const refusal = (e: ErrorEvent) => e.preventDefault();
beforeEach(() => window.addEventListener("error", refusal));
afterEach(() => {
  window.removeEventListener("error", refusal);
  endEdit("page-navigation");
  dispose();
  for (const toast of toasts()) dismissToast(toast.id);
  setToasts([]);
  resetStore();
  document.body.innerHTML = "";
});

const ID = "6a56b1c2-d3e4-4f50-8a9b-0c1d2e3f4a5b";
let seq = 0;
function mount(raw: string, format: "md" | "org", code: string) {
  const name = `Fence${++seq}`;
  const block: BlockDto = { id: `fence-${seq}`, raw, collapsed: false, children: [] };
  const page: PageDto = { name, kind: "page", title: name, pre_block: null, blocks: [block], format };
  loadSingle(page);
  startEditing(block.id, code.indexOf("\n") + 1);
  const root = document.createElement("div");
  document.body.appendChild(root);
  dispose = render(() => <For each={loadedPage(name)?.roots ?? []}>{(id) => <Block id={id} />}</For>, root);
  const editor = maybeEditorIn(root) as EditorDriver;
  return { editor, raw: () => doc.byId[block.id]!.raw };
}

const write = (editor: EditorDriver, text: string) =>
  editor.input(text, text.length, { inputType: "insertFromPaste" });

const formats = [
  ["md", "```js\nx\n```", `id:: ${ID}`, "```", `\nid:: other`],
  ["org", "#+BEGIN_SRC js\nx\n#+END_SRC", `:PROPERTIES:\n:id: ${ID}\n:END:`, "#+END_SRC", "\n:PROPERTIES:\n:id: other\n:END:"],
] as const;

describe("an id row typed after a closed fence in the code view", () => {
  onBothEditors(() => {
    it.each([formats[0]])("is refused in a %s block that has an id, and the text stays in the editor", (format, code, idRows, close, second) => {
      const stored = `${code}\n${idRows}`;
      const block = mount(stored, format, code);
      expect(block.editor.value()).toBe("x");
      const typed = `x\n${close}${second}`;
      write(block.editor, typed);
      expect(block.raw()).toBe(stored);
      expect(block.editor.value()).toBe(typed);
      expect(toasts().length).toBe(1);
    });

    it.each(formats)("is accepted in a %s block that had none, and can be typed on", (format, code, _rows, close, second) => {
      const block = mount(code, format, code);
      write(block.editor, `x\n${close}${second}`);
      expect(block.raw()).toContain("other");
      write(block.editor, `x\n${close}${second.replace("other", "other-one")}`);
      expect(block.raw()).toContain("other-one");
      expect(toasts()).toEqual([]);
    });

    // Once the code view is left, the row is hidden from the editor: no longer being typed.
    it.each([formats[0]])("cannot be overwritten in a %s block after the code view hid it", (format, code, _rows, close) => {
      const block = mount(code, format, code);
      write(block.editor, `x\n${close}\nid:: ${ID}`);
      const stored = block.raw();
      block.editor.keydown({ key: "Escape" });
      expect(block.editor.value()).toBe(`${code}\n${close}`);
      const typed = `${code}\nid:: other`;
      write(block.editor, typed);
      expect(block.raw()).toBe(stored);
      expect(block.editor.value()).toBe(typed);
      expect(toasts().length).toBe(1);
    });

    it.each(formats)("is code while the %s fence is open around it", (format, code, idRows) => {
      const stored = format === "org" ? `${idRows}\n${code}` : `${code}\n${idRows}`;
      const block = mount(stored, format, code);
      write(block.editor, "x\nid:: inside");
      expect(block.raw()).toBe(stored.replace("\nx\n", "\nx\nid:: inside\n"));
      expect(toasts()).toEqual([]);
    });
  });
});

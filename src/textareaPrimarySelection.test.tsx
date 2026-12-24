import { editorIn } from "./tests/editorDriver";
import { useEditorKind } from "./tests/editorKind";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "./document/editorController";
import { initParser } from "./text/parse";
import { resetStore } from "./document";
import { loadSingle } from "./document/workingSet";
import { loadedPage } from "./document/model";
import { Block } from "./render/BlockView";
import { installTextareaPrimarySelectionGuard } from "./editor/textareaPrimarySelection";

// GH #530. jsdom cannot show WebKitGTK's PRIMARY flavours; the native journey
// (scripts/e2e-editor-bugs.mjs) asserts the user outcome. This pins the
// mechanism that journey proves: every editing textarea has a placeholder
// element after its inner editor, so WebKit's selection serialization has an end.

beforeAll(() => initParser());
afterEach(() => {
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

// Old editor: WebKitGTK serializes a text box this way; CM6 has no text box.
describe("textarea PRIMARY-selection guard (GH #530)", () => {
  useEditorKind("textarea");
  it("the block editor textarea always carries a non-empty placeholder", () => {
    loadSingle({ name: "Primary", kind: "page", title: "Primary", pre_block: null, blocks: [
      { id: "one", raw: "single line block", collapsed: false, children: [] },
    ] });
    startEditing("one", 0);
    const mounted = mount(() => <For each={loadedPage("Primary")?.roots ?? []}>{(id) => <Block id={id} />}</For>);
    try {
      const editor = editorIn(mounted.root);
      const textarea = editor.element as HTMLTextAreaElement;
      expect(textarea.placeholder).not.toBe("");
    } finally {
      mounted.dispose();
    }
  });

  it("guards other textareas on focus and keeps a real placeholder", () => {
    const uninstall = installTextareaPrimarySelectionGuard();
    try {
      const bare = document.createElement("textarea");
      const hinted = document.createElement("textarea");
      hinted.placeholder = "Search";
      const input = document.createElement("input");
      document.body.append(bare, hinted, input);
      bare.focus();
      hinted.focus();
      input.focus();
      expect(bare.placeholder).not.toBe("");
      expect(hinted.placeholder).toBe("Search");
      expect(input.placeholder).toBe("");
    } finally {
      uninstall();
    }
  });
});

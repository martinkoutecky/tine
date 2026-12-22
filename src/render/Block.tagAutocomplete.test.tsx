import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import type { BlockDto, PageDto } from "../types";
import { Block } from "./BlockView";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

function page(raw: string): PageDto {
  const block: BlockDto = { id: "tag-ime", raw, collapsed: false, children: [] };
  return { name: "Tag IME", kind: "page", title: "Tag IME", pre_block: null, blocks: [block] };
}

describe("bare hashtag autocomplete after IME input (GH #167)", () => {
  it("shows tag choices for a committed CJK prefix at the visible editor boundary", async () => {
    loadSingle(page("#倘"));
    startEditing("tag-ime", "#倘".length);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Tag IME")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));

    try {
      const textarea = editorIn(root);
      textarea.focus();
      textarea.select(textarea.value().length, textarea.value().length);
      textarea.compositionStart("");
      textarea.reportInput({
        bubbles: true,
        inputType: "insertCompositionText",
        data: "倘",
        isComposing: true,
      });
      textarea.compositionEnd("倘");

      await vi.waitFor(() => {
        expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Create #倘");
      });
    } finally {
      dispose();
    }
  });
});

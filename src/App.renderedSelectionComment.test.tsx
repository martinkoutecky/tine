import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

vi.mock("./inputCapability", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./inputCapability")>()),
  touchPrimary: () => true,
  touchCapable: () => true,
  touchGestures: () => false,
}));

import { App } from "./App";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { node as docNode, resetStore } from "./document";
import { editingId, endEdit } from "./document/editorController";
import { bindTestHost } from "./document/host/wiring.test.support";
import { paneRouter, resetPaneLayoutToSingle } from "./navigation/panes";
import { firstLoadDone, setFirstLoadDone } from "./graphSession";

beforeAll(async () => {
  await initParser();
  await bindTestHost();
});

let disposeApp: (() => void) | undefined;
afterEach(() => {
  disposeApp?.();
  disposeApp = undefined;
  endEdit("blur");
  document.getSelection()?.removeAllRanges();
  resetStore();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
});

function textNode(within: Element, needle: string): Text {
  const walker = document.createTreeWalker(within, NodeFilter.SHOW_TEXT);
  let node = walker.nextNode() as Text | null;
  while (node && !node.textContent?.includes(needle)) node = walker.nextNode() as Text | null;
  if (!node) throw new Error(`no text node with ${needle}`);
  return node;
}

describe("App wiring of RenderedSelectionToolbar onComment", { timeout: 30_000 }, () => {
  it("creates and focuses a quoted comment through App's onComment handler", async () => {
    const page = {
      name: "Sel",
      title: "Sel",
      kind: "page" as const,
      id: "pages/Sel.md",
      format: "md" as const,
      pre_block: null,
      blocks: [{ id: "c1", raw: "alpha quoted omega", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPage").mockImplementation(async (name) => (name === page.name ? page : null));
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => (path === page.id ? page : null));
    setFirstLoadDone(false);

    const host = document.createElement("div");
    document.body.appendChild(host);
    disposeApp = render(() => <App />, host);

    await vi.waitFor(() => expect(firstLoadDone()).toBe(true));
    paneRouter("main").replaceActiveRoute({ kind: "page", name: page.name, pageKind: "page" });

    const blockEl = await vi.waitFor(() => {
      const el = host.querySelector('.main-content [data-rendered-block="c1"]');
      expect(el).not.toBeNull();
      return el!;
    });

    const text = textNode(blockEl, "quoted");
    const at = text.textContent!.indexOf("quoted");
    document.getSelection()!.setBaseAndExtent(text, at, text, at + "quoted".length);
    document.dispatchEvent(new Event("selectionchange"));

    const button = await vi.waitFor(() => {
      const el = document.querySelector<HTMLButtonElement>('[data-rendered-selection-toolbar] [data-selection-action="comment"]');
      expect(el).not.toBeNull();
      return el!;
    });

    button.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true }));
    button.click();

    const childId = docNode("c1")!.children[0];
    expect(childId).toBeTruthy();
    expect(docNode(childId)?.raw).toContain("tine.quote:: quoted");
    expect(editingId()).toBe(childId);
  });
});

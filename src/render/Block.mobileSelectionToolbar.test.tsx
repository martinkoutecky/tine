import { maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { loadedPage } from "../document/model";
import type { BlockDto } from "../types";
import { Block } from "./BlockView";
import { useEditorKind } from "../tests/editorKind";

const platform = vi.hoisted(() => ({ mobile: true }));
// A touch-first device (D-20261018-W1: the dock and docked selection toolbar follow the
// primary pointer, not the OS name). Swipes stay off: touchGestures() is not mocked.
vi.mock("../inputCapability", async (original) => ({
  ...(await original<typeof import("../inputCapability")>()),
  touchPrimary: () => platform.mobile,
  touchCapable: () => platform.mobile,
  touchGestures: () => false,
}));

beforeAll(() => initParser());

afterEach(() => {
  resetStore();
  document.body.innerHTML = "";
  platform.mobile = true;
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

async function mountEditor(mobile: boolean) {
  platform.mobile = mobile;
  const block: BlockDto = {
    id: "mobile-selection-toolbar",
    raw: "alpha selected omega",
    collapsed: false,
    children: [],
  };
  loadSingle({ name: "Mobile selection", kind: "page", title: "Mobile selection", pre_block: null, blocks: [block] });
  startEditing(block.id, 0);
  const mounted = mount(() => (
    <For each={loadedPage("Mobile selection")?.roots ?? []}>{(id) => <Block id={id} />}</For>
  ));
  const textarea = maybeEditorIn(mounted.root)!;
  textarea.element.focus();
  return { ...mounted, textarea };
}

async function mountSelectedEditor(mobile: boolean) {
  const mounted = await mountEditor(mobile);
  const { textarea } = mounted;
  textarea.select(6, 14);
  textarea.reportSelection(new Event("select", { bubbles: true }));
  await vi.waitFor(() => expect(mounted.root.querySelector(".sel-toolbar")).not.toBeNull());
  return { ...mounted, textarea, toolbar: mounted.root.querySelector<HTMLElement>(".sel-toolbar")! };
}

describe("selected-text toolbar platform ownership (GH #375)", () => {
  it.each([true, false])("keeps Comment at the right edge as an icon (touch=%s)", async mobile => {
    const mounted = await mountSelectedEditor(mobile);
    try {
      const button = mounted.toolbar.querySelector('[data-selection-action="comment"]')!;
      expect(button.querySelector("svg")).not.toBeNull();
      expect(mounted.toolbar.querySelector(":scope > button:last-of-type")).toBe(button);
      expect(button.getAttribute("title")).toContain("Ctrl/Cmd+R");
    } finally { mounted.dispose(); }
  });
  // A selection in another RENDERED block no longer hands off to that block's
  // editor (D-20261018-LP2): RenderedSelectionToolbar.test.tsx owns that path.
  // Old editor: only the text box reads its selection from DOM getters (GH #375).
  describe("old editor", () => {
    useEditorKind("textarea");
    it("tracks native selectionchange without a select or mouseup event", async () => {
      const mounted = await mountEditor(true);
      try {
        // WebView native selection getters change without desktop selection events.
        let start = 6;
        let end = 14;
        // Native WebView selection updates the DOM range without the desktop
        // select/mouseup events. Avoid jsdom's synthetic setSelectionRange events.
        Object.defineProperty(mounted.textarea.element, "selectionStart", { configurable: true, get: () => start });
        Object.defineProperty(mounted.textarea.element, "selectionEnd", { configurable: true, get: () => end });
        document.dispatchEvent(new Event("selectionchange"));
        expect(mounted.root.querySelector("[data-mobile-selection-toolbar]")).not.toBeNull();
        start = end;
        mounted.textarea.reportSelection(new Event("selectionchange"));
        expect(mounted.root.querySelector("[data-mobile-selection-toolbar]")).toBeNull();
      } finally {
        mounted.dispose();
      }
    });
  });

  // Old editor: only the text box reads its selection from DOM getters (GH #375).
  describe("old editor", () => {
    useEditorKind("textarea");
    it("ignores selection changes owned by another focused control", async () => {
      const mounted = await mountEditor(true);
      const other: HTMLTextAreaElement = document.createElement("textarea");
      document.body.append(other);
      try {
        // Native textarea getters simulate a selection owned by another control.
        other.focus();
        Object.defineProperty(mounted.textarea.element, "selectionStart", { configurable: true, get: () => 6 });
        Object.defineProperty(mounted.textarea.element, "selectionEnd", { configurable: true, get: () => 14 });
        document.dispatchEvent(new Event("selectionchange"));
        expect(mounted.root.querySelector("[data-mobile-selection-toolbar]")).toBeNull();
      } finally {
        other.remove();
        mounted.dispose();
      }
    });
  });

  it("marks the mobile formatting surface for keyboard-dock positioning", async () => {
    const mounted = await mountSelectedEditor(true);
    try {
      expect(mounted.toolbar.classList.contains("sel-toolbar-mobile")).toBe(true);
      expect(mounted.toolbar.dataset.mobileSelectionToolbar).toBe("");
    } finally {
      mounted.dispose();
    }
  });

  it("keeps desktop selection formatting editor-anchored", async () => {
    const mounted = await mountSelectedEditor(false);
    try {
      expect(mounted.toolbar.classList.contains("sel-toolbar-mobile")).toBe(false);
      expect(mounted.toolbar.hasAttribute("data-mobile-selection-toolbar")).toBe(false);
    } finally {
      mounted.dispose();
    }
  });
});

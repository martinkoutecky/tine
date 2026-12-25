import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QuickSwitcher } from "./QuickSwitcher";
import { closeSwitcher, openCommandPalette, switcherOpen } from "../../ui";
import { focusedPaneId, resetPaneLayoutToSingle } from "../../navigation/panes";
import { makePdfRoute } from "../../navigation/router";
import { interfaceZoom, installInterfaceZoomKeys, zoomIn, zoomOut, zoomReset } from "../../prefs/zoom";
import { shortcutKey } from "../../base/shortcutKey";
import { activePane, current as currentRouter, installPaneFocusTracking } from "../../navigation";
import { checkDocumentZoom, focusZoomPane } from "./QuickSwitcher.zoom.test.support";

let dispose: (() => void) | undefined;
let stopTracking: () => void;
beforeEach(() => { stopTracking = installPaneFocusTracking(); });

afterEach(() => {
  dispose?.();
  dispose = undefined;
  closeSwitcher();
  stopTracking();
  zoomReset();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  document.body.innerHTML = "";
});

describe("Reset interface zoom command (GH #522)", () => {
  it.each([
    { name: "enlarged notes", adjust: zoomIn, current: { kind: "page", name: "Notes", pageKind: "page", block: "focused-block" } },
    { name: "reduced PDF", adjust: zoomOut, current: makePdfRoute("paper.pdf", "Paper") },
    { name: "already default", adjust: zoomReset, current: { kind: "journals" } },
  ] as const)("resets $name through the searchable palette without navigating", async ({ adjust, current }) => {
    resetPaneLayoutToSingle({ tabs: [{ history: [current], pos: 0, pinned: false }], activeIndex: 0 });
    focusZoomPane();
    adjust();
    if (interfaceZoom() !== 1) {
      expect(localStorage.getItem("logseq-claude.zoom")).toBe(String(interfaceZoom()));
    }
    const previousRoute = { ...currentRouter().route() };
    const previousPane = focusedPaneId();
    const root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => <QuickSwitcher />, root);
    openCommandPalette();
    const input = document.querySelector<HTMLInputElement>('[role="combobox"]')!;
    input.value = "reset zoom";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => {
      const option = [...document.querySelectorAll<HTMLElement>('[role="option"]')]
        .find((el) => el.textContent?.includes("Reset interface zoom"));
      expect(option).toBeDefined();
    });
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    expect(interfaceZoom()).toBe(1);
    expect(localStorage.getItem("logseq-claude.zoom")).toBeNull();
    expect(switcherOpen()).toBe(false);
    expect(currentRouter().route()).toEqual(previousRoute);
    expect(focusedPaneId()).toBe(previousPane);
  });

  it("keeps Ctrl+0 owned by the focused PDF pane and working for notes", async () => {
    zoomIn();
    currentRouter().openInNewTab(makePdfRoute("paper.pdf", "Paper"), true);
    focusZoomPane();
    const uninstall = installInterfaceZoomKeys(activePane, shortcutKey);
    try {
      const pdfKey = new KeyboardEvent("keydown", { key: "0", ctrlKey: true, cancelable: true });
      window.dispatchEvent(pdfKey);
      expect(pdfKey.defaultPrevented).toBe(false);
      expect(interfaceZoom()).toBe(1.1);
      await checkDocumentZoom();
      currentRouter().openInNewTab({ kind: "journals" }, true);
      const notesKey = new KeyboardEvent("keydown", { key: "0", ctrlKey: true, cancelable: true });
      window.dispatchEvent(notesKey);
      expect(notesKey.defaultPrevented).toBe(true);
      expect(interfaceZoom()).toBe(1);
    } finally {
      uninstall();
    }
  });
});

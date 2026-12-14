import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QuickSwitcher } from "./QuickSwitcher";
import { closeSwitcher, openCommandPalette, switcherOpen } from "../../ui";
import { focusedPaneId, resetPaneLayoutToSingle } from "../../navigation/panes";
import type { Route } from "../../routeTypes";
import { interfaceZoom, installInterfaceZoomKeys, zoomIn, zoomOut, zoomReset } from "../../zoom";
import { activePane, current as currentRouter, installPaneFocusTracking } from "../../navigation";
import { focusZoomPane } from "./QuickSwitcher.zoom.test.support";

let dispose: (() => void) | undefined;
let stopTracking: () => void;
beforeEach(() => { stopTracking = installPaneFocusTracking(); });

afterEach(() => {
  dispose?.();
  dispose = undefined;
  closeSwitcher();
  focusZoomPane("notes");
  stopTracking();
  zoomReset();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  document.body.innerHTML = "";
});

describe("Reset interface zoom command (GH #522)", () => {
  it.each([
    { name: "enlarged notes", adjust: zoomIn, current: { kind: "page", name: "Notes", pageKind: "page", block: "focused-block" } },
    // og shows PDFs in their own pane (activePane) rather than as a pane route.
    { name: "reduced PDF", adjust: zoomOut, current: { kind: "journals" }, pdf: true },
    { name: "already default", adjust: zoomReset, current: { kind: "journals" } },
  ] satisfies { name: string; adjust: () => void; current: Route; pdf?: boolean }[])("resets $name through the searchable palette without navigating", async ({ adjust, current, pdf }) => {
    resetPaneLayoutToSingle({ tabs: [{ history: [current], pos: 0, pinned: false }], activeIndex: 0 });
    focusZoomPane(pdf ? "pdf" : "notes");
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
    const input = root.querySelector<HTMLInputElement>('[role="combobox"]')!;
    input.value = "reset zoom";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => {
      const option = [...root.querySelectorAll<HTMLElement>('[role="option"]')]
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

  // og keeps the PDF in its own pane (activePane), where master routes PDFs inside
  // panes; the ownership contract is the same: the focused PDF owns Ctrl+0.
  it("keeps Ctrl+0 owned by the focused PDF pane and working for notes", () => {
    zoomIn();
    focusZoomPane("pdf");
    const uninstall = installInterfaceZoomKeys(activePane);
    try {
      const pdfKey = new KeyboardEvent("keydown", { key: "0", ctrlKey: true, cancelable: true });
      window.dispatchEvent(pdfKey);
      expect(pdfKey.defaultPrevented).toBe(false);
      expect(interfaceZoom()).toBe(1.1);
      focusZoomPane("notes");
      const notesKey = new KeyboardEvent("keydown", { key: "0", ctrlKey: true, cancelable: true });
      window.dispatchEvent(notesKey);
      expect(notesKey.defaultPrevented).toBe(true);
      expect(interfaceZoom()).toBe(1);
    } finally {
      uninstall();
    }
  });
});

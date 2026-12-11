import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { current, installPaneFocusTracking, resetPaneLayoutToSingle, splitPane } from ".";

describe("pane focus tracking", () => {
  let stop: () => void;
  let split: string;

  beforeEach(() => {
    resetPaneLayoutToSingle();
    split = splitPane("main", "row", { focusNew: false })!;
    stop = installPaneFocusTracking();
    document.body.innerHTML = `
      <div data-pane-id="${split}"><input id="inside" /></div>
      <div class="overlay"><input id="outside" /></div>
      <button id="pane-neutral" data-pane-focus-neutral>Go back</button>
    `;
  });

  afterEach(() => {
    stop();
    resetPaneLayoutToSingle();
    document.body.replaceChildren();
  });

  const focusInside = () => document.querySelector<HTMLInputElement>("#inside")!.focus();

  it("focus inside a pane retargets navigation", () => {
    focusInside();
    expect(current().paneId).toBe(split);
  });

  it("focus in a pane-neutral overlay keeps navigation aimed at the split pane", () => {
    focusInside();
    document.querySelector<HTMLInputElement>("#outside")!.focus();
    expect(current().paneId).toBe(split);
  });

  it("an outside pointer press selects main", () => {
    focusInside();
    document.querySelector("#outside")!.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(current().paneId).toBe("main");
  });

  it("a pane-targeted global control preserves the focused split pane", () => {
    focusInside();
    document.querySelector("#pane-neutral")!.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(current().paneId).toBe(split);
  });

  it("keeps the active pane for a middle-button background-tab gesture", () => {
    focusInside();
    document.querySelector("#outside")!.dispatchEvent(new MouseEvent("pointerdown", {
      bubbles: true,
      button: 1,
    }));
    expect(current().paneId).toBe(split);
  });
});

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { current, installPaneFocusTracking, resetPaneLayoutToSingle, splitPane } from ".";
import { closePane, focusPane, focusedPaneId, layoutPaneIds, restorePaneLayout } from "./panes";

describe("pane focus tracking", () => {
  let stop: () => void;
  let split: string;
  let third: string;

  function panes(ids: string[]) {
    document.body.innerHTML = `
      ${ids.map((id) => `<div data-pane-id="${id}"><input id="in-${id}" /></div>`).join("")}
      <div class="overlay"><input id="outside" /></div>
      <button id="button">A new button, unmarked</button>
    `;
  }

  beforeEach(() => {
    resetPaneLayoutToSingle();
    split = splitPane("main", "row", { focusNew: false })!;
    third = splitPane(split, "col", { focusNew: false })!;
    stop = installPaneFocusTracking();
    panes(["main", split, third]);
  });

  afterEach(() => {
    stop();
    resetPaneLayoutToSingle();
    document.body.replaceChildren();
  });

  const focusInside = (id = split) => document.querySelector<HTMLInputElement>(`#in-${id}`)!.focus();
  const press = (selector: string, init: PointerEventInit = {}) => {
    const event = new MouseEvent("pointerdown", { bubbles: true, ...init });
    Object.defineProperty(event, "pointerType", { value: init.pointerType ?? "mouse" });
    document.querySelector(selector)!.dispatchEvent(event);
  };

  it("focus inside a pane retargets navigation", () => {
    focusInside();
    expect(current().paneId).toBe(split);
  });

  it("focus in an overlay outside the panes keeps navigation aimed at the split pane", () => {
    focusInside();
    document.querySelector<HTMLInputElement>("#outside")!.focus();
    expect(current().paneId).toBe(split);
  });

  it.each(["mouse", "touch", "pen"])("a %s press outside every pane leaves the user in their pane", (pointerType) => {
    for (const id of [split, third]) {
      focusInside(id);
      for (const target of ["#outside", "#button", "body"]) {
        for (const button of [0, 1, 2]) {
          press(target, { button, pointerType });
          expect(current().paneId).toBe(id);
        }
      }
    }
  });

  it("a press in a pane still moves the user there, a middle press does not", () => {
    focusInside();
    press(`#in-main`, { button: 1 });
    expect(current().paneId).toBe(split);
    press(`#in-main`);
    expect(current().paneId).toBe("main");
  });

  it("when the user's pane is closed, a pane that exists is used, the same one every time", () => {
    for (const run of [1, 2]) {
      resetPaneLayoutToSingle();
      split = splitPane("main", "row", { focusNew: false })!;
      third = splitPane(split, "col", { focusNew: false })!;
      focusPane(split);
      closePane(split);
      press("#button");
      expect(focusedPaneId(), `run ${run}`).toBe(third);
      expect(layoutPaneIds()).toContain(focusedPaneId());
    }
  });

  it("when another layout replaces the panes, a pane of the new one is used", () => {
    focusInside(third);
    restorePaneLayout({ kind: "split", dir: "row", ratio: 0.5, children: [
      { kind: "pane", paneId: "other-a" }, { kind: "pane", paneId: "other-b" },
    ] }, new Map(), "gone");
    press("#button");
    expect(focusedPaneId()).toBe("other-a");
  });

  it("changes nothing with one pane", () => {
    resetPaneLayoutToSingle();
    panes(["main"]);
    press("#button");
    expect(current().paneId).toBe("main");
    expect(layoutPaneIds()).toEqual(["main"]);
  });
});

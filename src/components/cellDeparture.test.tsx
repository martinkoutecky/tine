import { expect, it, vi } from "vitest";
import { batch } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { mainPaneRouter as router } from "../navigation/router";
import { PaneContext } from "../navigation";
import { installKeybindings } from "../actions/keybindings";
import { PageView } from "../render/Page";
import { SurfaceContext } from "../render/BlockView";
import { cellSel } from "../actions";
import { setCellSel } from "../sheet/selection";
import { undo, resetStore } from "../document";
import { pageToDto } from "../document/convert";

const page = (name: string) => ({
  id: "pages/" + name + ".md", name, title: name, rev: "base", kind: "page" as const, pre_block: null,
  blocks: name === "Other" ? [{ id: "other", raw: "Destination", collapsed: false, children: [] }] :
    [{ id: "grid", properties: [["tine.view", "grid"] as [string,string]], raw: "Grid\ntine.view:: grid", collapsed: false, children: [
      { id: "row", raw: "", collapsed: false, children: [
        { id: "cell", raw: "Alpha", collapsed: false, children: [] }
      ] }
    ] }]
});

it.each(["tab","gap","click","drag"])("%s leaves the departed sheet intact", async mode => {
  vi.spyOn(backend(), "getPage").mockImplementation(async name => page(name));
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => page(path.slice(6,-3)));
  const off = installKeybindings();
  const host = document.createElement("div");
  document.body.append(host);
  router.replaceActiveRoute({ kind: "page", name: "Cold", pageKind: "page" });
  router.openInNewTab({ kind: "page", name: "Other", pageKind: "page" }, false);
  const dispose = render(() => <PaneContext.Provider value={{ paneId: "main", router }}>
    <SurfaceContext.Provider value="main"><PageView /></SurfaceContext.Provider>
  </PaneContext.Provider>, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".sheet-cell")?.textContent, host.textContent ?? "").toContain("Alpha"));
    const line = mode === "click" || mode === "drag";
    const pointer = (kind: string, clientX: number) => new MouseEvent(kind, { bubbles: true, cancelable: true, clientX, clientY: 15, button: 0 });
    if (line) {
      const cell = host.querySelector<HTMLElement>(".sheet-cell")!;
      cell.getBoundingClientRect = () => ({ left: 0, right: 100, width: 100, top: 0, bottom: 30, height: 30 } as DOMRect);
      expect(cell.parentElement!.dispatchEvent(pointer("pointerdown", 100))).toBe(false);
      if (mode === "drag") window.dispatchEvent(pointer("pointermove", 160));
    } else {
      setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
      expect(cellSel()?.gridId).toBe("grid");
    }
    const before = pageToDto("Cold");
    if (mode === "gap") {
      batch(() => {
        dispose();
        document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
        expect(pageToDto("Cold")).toEqual(before);
      });
      return;
    }
    router.activateNextTab();
    await vi.waitFor(() => expect(host.textContent).toContain("Destination"));
    expect(host.textContent).not.toContain("Alpha");
    if (line) window.dispatchEvent(pointer("pointerup", 160));
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: line ? "q" : "Delete", bubbles: true, cancelable: true }));
    expect.soft(pageToDto("Cold")).toEqual(before);
    expect.soft(cellSel()).toBeNull();
    undo();
    expect(pageToDto("Cold")).toEqual(before);
  } finally {
    dispose(); off(); host.remove(); setCellSel(null); resetStore(); router.resetTabsToJournals(); vi.restoreAllMocks();
  }
});

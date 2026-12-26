import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

// Lenis is replaced by a recorder of the wrapper elements it is given: what is measured is which
// pane scrollers are smoothed.
const made: { wrapper: HTMLElement; destroyed: boolean }[] = [];
vi.mock("lenis", () => ({
  default: class {
    rec: { wrapper: HTMLElement; destroyed: boolean };
    constructor(options: { wrapper: HTMLElement }) { this.rec = { wrapper: options.wrapper, destroyed: false }; made.push(this.rec); }
    raf() {}
    destroy() { this.rec.destroyed = true; }
  },
}));
const { setSmoothScroll } = await import("./smoothScroll");
const { backend } = await import("../interface");
const { PaneTree } = await import("../App");
const { layoutRoot, paneRouter, restorePaneLayout } = await import("../navigation/panes");

const snapshot = (name: string) => ({
  tabs: [{ history: [{ kind: "page" as const, name, pageKind: "page" as const }], pos: 0, pinned: false }],
  activeIndex: 0,
});
const live = () => made.filter((m) => !m.destroyed).map((m) => m.wrapper);
afterEach(() => { setSmoothScroll(false); made.length = 0; document.body.innerHTML = ""; vi.restoreAllMocks(); });

describe("smooth scrolling and the panes' scrollers", () => {
  it("smooths every pane, also the new scroller after a PDF, and none after it is switched off", () => {
    vi.spyOn(backend(), "setSmoothScroll").mockResolvedValue();
    restorePaneLayout(
      { kind: "split", dir: "row", ratio: 0.5, children: [{ kind: "pane", paneId: "main" }, { kind: "pane", paneId: "pane-2" }] },
      new Map([["main", snapshot("Left")], ["pane-2", snapshot("Right")]]),
      "main",
    );
    const root = document.createElement("div");
    document.body.append(root);
    setSmoothScroll(true); // before any pane is on screen, as at startup
    const dispose = render(() => <PaneTree node={layoutRoot()} path={[]} />, root);
    const scrollers = () => [...root.querySelectorAll<HTMLElement>(".main-content")];
    try {
      expect(scrollers()).toHaveLength(2);
      expect(live()).toEqual(scrollers());

      const left = scrollers()[0];
      paneRouter("main").openRoute({ kind: "pdf", viewId: "v1", filename: "../assets/paper.pdf", label: "paper" });
      expect(scrollers()).toHaveLength(1);
      expect(live()).toEqual(scrollers());
      // The PDF pane has no scroller: never the other pane's.
      expect(paneRouter("main").scroller()).toBeNull();

      paneRouter("main").goBack();
      expect(scrollers()).toHaveLength(2);
      expect(scrollers()[0]).not.toBe(left);
      expect(new Set(live())).toEqual(new Set(scrollers()));

      setSmoothScroll(false);
      expect(live()).toEqual([]);
    } finally { dispose(); }
  });
});

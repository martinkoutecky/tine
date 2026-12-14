import { it, vi, expect } from "vitest";
import { blk, page, mount, installBlockEditorLifecycle } from "./tests/blockEditorTestkit";
import { ensurePageLoaded, node, undo } from "./document";
import { setGraphMeta } from "./graphSession";
import { Block } from "./render/BlockView";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { openInPageFind, closeInPageFind, setInPageFindQuery, inPageFindMatches, refreshInPageFindHighlights } from "./inpageFind";
import { replaceAllInPageFindMatches } from "./inpageReplace";
vi.mock("./references", async original => ({ ...await original<typeof import("./references")>(), blockRefCount: () => 1 }));
installBlockEditorLifecycle();
it.each(["", " \ue001"])("badge and hidden digit %s", async tail => {
  setGraphMeta({ block_hidden_properties: ["secret"] } as Parameters<typeof setGraphMeta>[0]);
  const raw = "1" + tail + "\nsecret:: 1";
  ensurePageLoaded(page("P", [blk("a", "host")]));
  ensurePageLoaded(page("Other", [blk("b", raw)]));
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "P", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  const { root, dispose } = mount(() => <div data-pane-id="main"><Block id="b" /></div>);
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
  try {
    openInPageFind();
    setInPageFindQuery("1");
    await Promise.resolve();
    await refreshInPageFindHighlights();
    const text = root.querySelector(".block-content")?.textContent;
    const badge = root.querySelector(".block-refs-count")?.textContent;
    const hits = inPageFindMatches();
    const result = replaceAllInPageFindMatches("X");
    expect(hits).toHaveLength(2);
    if (tail) {
      expect(result).toEqual({ replaced: 0, skipped: 2, refused: "unprovable" });
      expect(node("b")?.raw).toBe(raw);
    }
    expect(badge).toBe("1");
    expect(text).not.toContain("secret");
    if (result.replaced) expect(undo()).toBe(true);
    expect(node("b")?.raw).toBe(raw);
  } finally {
    setInPageFindQuery("");
    closeInPageFind({restoreFocus:false});
    dispose();
    setGraphMeta(null);
  }
});

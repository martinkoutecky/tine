import { it, vi, expect } from "vitest";
import { blk, page, mount, installBlockEditorLifecycle } from "./tests/blockEditorTestkit";
import { ensurePageLoaded, node, undo } from "./document";
import { setGraphMeta } from "./graphSession";
import { Block } from "./render/BlockView";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { openInPageFind, closeInPageFind, setInPageFindQuery, inPageFindMatches, refreshInPageFindHighlights } from "./inpageFind";
import { replaceAllInPageFindMatches } from "./inpageReplace";
vi.mock("./references/blockRefCounts", async original => ({ ...await original<typeof import("./references/blockRefCounts")>(), blockRefCount: (id: string) => id === "b" ? 1 : 0 }));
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
    expect(hits).toHaveLength(1);
    expect(result).toEqual({ replaced: 1, skipped: 0 });
    expect(badge).toBe("1");
    expect(text).not.toContain("secret");
    expect(node("b")?.raw).toBe("X" + tail + "\nsecret:: 1");
    expect(undo()).toBe(true);
    expect(node("b")?.raw).toBe(raw);
  } finally {
    setInPageFindQuery("");
    closeInPageFind({restoreFocus:false});
    dispose();
    setGraphMeta(null);
  }
});

const owners = new WeakMap<Element, string>();
vi.mock("./render/renderedSelection", async original => {
  const real = await original<typeof import("./render/renderedSelection")>();
  return { ...real, noteInstanceOwner(el: Element, owner: string) {
    owners.set(el, owner);
    real.noteInstanceOwner(el, owner);
  } };
});

it.each(["single", "all"])("binds %s to the read copy while its sibling is editing", async action => {
  const raw = "1 alpha 1 beta";
  ensurePageLoaded(page("P", [blk("a", "host")]));
  ensurePageLoaded(page("Other", [{ ...blk("b", raw), children: [blk("c", "other")] }]));
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "P", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  const { root, dispose } = mount(() => <div data-pane-id="main"><Block id="b" /><Block id="b" /></div>);
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
  try {
    const { startEditing } = await import("./document/editorController");
    const { activateInPageFindIndex, findPub } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
    const { maybeEditorIn } = await import("./tests/editorDriver");
    const owner = owners.get(root.querySelector(".block-content-wrapper")!);
    expect(owner).toBeDefined();
    startEditing("b", 0, owner!);
    expect(maybeEditorIn(root)?.value()).toBe(raw);
    expect(root.querySelector("[data-block-id=b] .block-content")?.textContent).toContain("other");
    expect(root.querySelectorAll("[data-block-id=b] .block-refs-count")).not.toHaveLength(0);
    openInPageFind();
    const search = async (q: string, index: number) => {
      setInPageFindQuery(q);
      activateInPageFindIndex(index);
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      await refreshInPageFindHighlights();
      expect(findPub().active).toMatchObject({ blockId: "b", ordinalInBlock: index });
    };
    const replace = action === "single" ? replaceActiveInPageFindMatch : replaceAllInPageFindMatches;
    await search("1", 1);
    expect(inPageFindMatches().filter(m => m.blockId === "b")).toHaveLength(2);
    expect(replace("X")).toEqual({ replaced: action === "single" ? 1 : 2, skipped: 0 });
    expect(node("b")?.raw).toBe(action === "single" ? "1 alpha X beta" : "X alpha X beta");
    expect(maybeEditorIn(root)?.value()).toBe(action === "single" ? "1 alpha X beta" : "X alpha X beta");
    await search("alpha", 0);
    expect(replace("X")).toEqual({ replaced: 1, skipped: 0 });
    expect(node("b")?.raw).toBe(action === "single" ? "1 X X beta" : "X X X beta");
    expect(maybeEditorIn(root)?.value()).toBe(action === "single" ? "1 X X beta" : "X X X beta");
    expect(undo()).toBe(true);
    expect(undo()).toBe(true);
    expect(node("b")?.raw).toBe(raw);
  } finally {
    setInPageFindQuery("");
    closeInPageFind({restoreFocus:false});
    dispose();
  }
});

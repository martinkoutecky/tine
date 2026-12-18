import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { initParser } from "./parse";
import { node, resetStore, tryFreezeGraphRewrite } from "../document";
import { loadSingle } from "../document/workingSet";
import { setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import { bumpGraphEpoch } from "../graphSession";
import { editingId, endEdit, startEditing } from "../editorController";
import { editorIn } from "../tests/editorDriver";
import { Block, SurfaceContext } from "./BlockView";
import { BlockList } from "./BlockList";

beforeAll(() => initParser());
afterEach(() => {
  endEdit("page-navigation");
  resetStore();
  bumpGraphEpoch();
  document.body.replaceChildren();
});

describe("fold and read-only freshness across graph-rewrite freeze and anchor moves (step-wactions-folds)", () => {
  it("BlockList mounted during a rename/restore freeze clears read-only and saves arrow folds after thaw (F1, F2a)", () => {
    loadSingle({
      name: "Renamed", title: "Renamed", kind: "page", format: "md", pre_block: null,
      blocks: [{ id: "root", raw: "Root", collapsed: false, children: [{ id: "child", raw: "Child", collapsed: false, children: [] }] }],
    });
    const host = document.createElement("div");
    document.body.append(host);
    const release = tryFreezeGraphRewrite()!;
    const dispose = render(() => <BlockList ids={["root"]} />, host);
    try {
      const wrapper = () => host.querySelector<HTMLElement>('[data-block-id="root"] .block-content-wrapper')!;
      const toggle = () => host.querySelector<HTMLElement>('[data-block-id="root"] .collapse-toggle')!;

      // While frozen: styled read-only, row-padding press refuses edit, and fold press changes neither file nor session store.
      expect(wrapper().classList.contains("read-only")).toBe(true);
      wrapper().dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      expect(editingId()).toBeNull();
      toggle().click();
      expect(node("root")?.raw).toBe("Root");
      expect(host.querySelector('[data-block-id="child"]')).not.toBeNull();

      // After thaw: read-only class clears immediately (matching the press gate), and the arrow writes the file.
      release();
      expect(wrapper().classList.contains("read-only")).toBe(false);
      toggle().click();
      expect(node("root")?.raw).toBe("Root\ncollapsed:: true");
      expect(node("root")?.collapsed).toBe(true);
      expect(host.querySelector('[data-block-id="child"]')).toBeNull();

      // Expanding writes back to the file, and pressing row padding starts editing (class and gate agree).
      toggle().click();
      expect(node("root")?.raw).toBe("Root");
      expect(node("root")?.collapsed).toBe(false);
      expect(host.querySelector('[data-block-id="child"]')).not.toBeNull();

      wrapper().dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      expect(editingId()).toBe("root");
    } finally {
      dispose();
    }
  });

  it("CollapseAllBorder mounted during a freeze writes the file after thaw (F1)", () => {
    loadSingle({
      name: "Border", title: "Border", kind: "page", format: "md", pre_block: null,
      blocks: [{
        id: "r", raw: "Root", collapsed: false,
        children: [{ id: "c", raw: "Child", collapsed: false, children: [{ id: "g", raw: "Grand", collapsed: false, children: [] }] }],
      }],
    });
    const host = document.createElement("div");
    document.body.append(host);
    const release = tryFreezeGraphRewrite()!;
    const dispose = render(() => <BlockList ids={["r"]} />, host);
    try {
      release();
      host.querySelector<HTMLElement>('[data-block-id="r"] .block-children-left-border')!.click();
      expect(node("c")?.raw).toBe("Child\ncollapsed:: true");
      expect(node("c")?.collapsed).toBe(true);
      expect(host.querySelector('[data-block-id="g"]')).toBeNull();
    } finally {
      dispose();
    }
  });

  it("standalone Block (zoom/sidebar root) mounted during a freeze clears read-only class after thaw (F1, F2a)", () => {
    loadSingle({
      name: "Zoom", title: "Zoom", kind: "page", format: "md", pre_block: null,
      blocks: [{ id: "z", raw: "Zoom root", collapsed: false, children: [{ id: "zk", raw: "Zoom kid", collapsed: false, children: [] }] }],
    });
    const host = document.createElement("div");
    document.body.append(host);
    const release = tryFreezeGraphRewrite()!;
    const dispose = render(() => <SurfaceContext.Provider value="main"><Block id="z" /></SurfaceContext.Provider>, host);
    try {
      const wrapper = host.querySelector<HTMLElement>('[data-block-id="z"] .block-content-wrapper')!;
      expect(wrapper.classList.contains("read-only")).toBe(true);
      release();
      expect(wrapper.classList.contains("read-only")).toBe(false);
      host.querySelector<HTMLElement>('[data-block-id="z"] .collapse-toggle')!.click();
      expect(node("z")?.raw).toBe("Zoom root\ncollapsed:: true");
      expect(node("z")?.collapsed).toBe(true);
    } finally {
      dispose();
    }
  });

  it("moving page A's first anchor block to writable page C does not stale-cache A's remaining rows when A turns read-only (F1 sibling)", () => {
    const byId: Record<string, StoreNode> = {
      a1: { id: "a1", raw: "A1", collapsed: false, parent: null, page: "A", children: [] },
      a2: { id: "a2", raw: "A2", collapsed: false, parent: null, page: "A", children: ["ak2"] },
      ak2: { id: "ak2", raw: "AK2", collapsed: false, parent: "a2", page: "A", children: [] },
      a3: { id: "a3", raw: "A3", collapsed: false, parent: null, page: "A", children: ["ak3"] },
      ak3: { id: "ak3", raw: "AK3", collapsed: false, parent: "a3", page: "A", children: [] },
      c1: { id: "c1", raw: "C1", collapsed: false, parent: null, page: "C", children: [] },
    };
    const pages: FeedPage[] = [
      { name: "A", kind: "page", title: "A", preBlock: null, roots: ["a1", "a2", "a3"], format: "md", readOnly: false, guide: false },
      { name: "C", kind: "page", title: "C", preBlock: null, roots: ["c1"], format: "md", readOnly: false, guide: false },
    ];
    setDoc({ byId, pages, feed: ["A"], loaded: true });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <BlockList ids={["a1", "a2", "a3"]} />, host);
    try {
      setDoc("byId", "a1", "page", "C");
      setDoc("pages", 0, "readOnly", true);
      for (const id of ["a2", "a3"] as const) {
        const wrapper = host.querySelector<HTMLElement>(`[data-block-id="${id}"] .block-content-wrapper`)!;
        expect(wrapper.classList.contains("read-only")).toBe(true);
        wrapper.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
        expect(editingId()).toBeNull();
        host.querySelector<HTMLElement>(`[data-block-id="${id}"] .collapse-toggle`)!.click();
        expect(node(id)?.raw).toBe(id.toUpperCase());
        expect(host.querySelector(`[data-block-id="ak${id.slice(1)}"]`)).toBeNull();
      }
    } finally {
      dispose();
    }
  });

  it("deleting page A's first anchor block re-anchors A's remaining rows so A turning read-only still propagates (F1 sibling)", () => {
    const byId: Record<string, StoreNode> = {
      a1: { id: "a1", raw: "A1", collapsed: false, parent: null, page: "A", children: [] },
      a2: { id: "a2", raw: "A2", collapsed: false, parent: null, page: "A", children: ["ak2"] },
      ak2: { id: "ak2", raw: "AK2", collapsed: false, parent: "a2", page: "A", children: [] },
    };
    const pages: FeedPage[] = [
      { name: "A", kind: "page", title: "A", preBlock: null, roots: ["a1", "a2"], format: "md", readOnly: false, guide: false },
    ];
    setDoc({ byId, pages, feed: ["A"], loaded: true });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <BlockList ids={["a1", "a2"]} />, host);
    try {
      setDoc("byId", "a1", undefined as unknown as StoreNode);
      setDoc("pages", 0, "readOnly", true);
      const wrapper = host.querySelector<HTMLElement>('[data-block-id="a2"] .block-content-wrapper')!;
      expect(wrapper.classList.contains("read-only")).toBe(true);
      host.querySelector<HTMLElement>('[data-block-id="a2"] .collapse-toggle')!.click();
      expect(node("a2")?.raw).toBe("A2");
      expect(host.querySelector('[data-block-id="ak2"]')).toBeNull();
    } finally {
      dispose();
    }
  });

  it("open block editor turns readOnly while a graph-rewrite freeze is active and writable after thaw", () => {
    loadSingle({
      name: "Editing", title: "Editing", kind: "page", format: "md", pre_block: null,
      blocks: [{ id: "e1", raw: "Draft", collapsed: false, children: [] }],
    });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <BlockList ids={["e1"]} />, host);
    try {
      startEditing("e1");
      const editor = editorIn(host);
      expect(editor.isReadOnly()).toBe(false);

      const release = tryFreezeGraphRewrite()!;
      expect(editor.isReadOnly()).toBe(true);

      release();
      expect(editor.isReadOnly()).toBe(false);
    } finally {
      dispose();
    }
  });
});

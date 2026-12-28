import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { blockRegions, initParser } from "../text/parse";
import { node, resetStore, tryFreezeGraphRewrite } from "../document";
import { loadSingle } from "../document/workingSet";
import { loadedPage, setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import { bumpGraphEpoch } from "../graphSession";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { editorIn, type EditorKind } from "../tests/editorDriver";
import { useEditorKind } from "../tests/editorKind";
import { CommentSurface } from "../comments/view/CommentSurface";
import { persistCommentMarginHidden } from "../prefs/commentMarginPref";
import { resetCommentAuthorNameForTests } from "../comments/commentIdentity";
import { Block, SurfaceContext } from "./BlockView";
import { BlockList } from "./BlockList";

beforeAll(() => initParser());
afterEach(() => {
  endEdit("page-navigation");
  resetStore();
  bumpGraphEpoch();
  vi.restoreAllMocks();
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
      a1: { id: "a1", raw: "A1", collapsed: false, parent: null, page: "A", children: [], ...blockNow() },
      a2: { id: "a2", raw: "A2", collapsed: false, parent: null, page: "A", children: ["ak2"], ...blockNow() },
      ak2: { id: "ak2", raw: "AK2", collapsed: false, parent: "a2", page: "A", children: [], ...blockNow() },
      a3: { id: "a3", raw: "A3", collapsed: false, parent: null, page: "A", children: ["ak3"], ...blockNow() },
      ak3: { id: "ak3", raw: "AK3", collapsed: false, parent: "a3", page: "A", children: [], ...blockNow() },
      c1: { id: "c1", raw: "C1", collapsed: false, parent: null, page: "C", children: [], ...blockNow() },
    };
    const pages: FeedPage[] = [
      { name: "A", kind: "page", title: "A", preBlock: null, roots: ["a1", "a2", "a3"], format: "md", readOnly: false, guide: false, ...pageNow() },
      { name: "C", kind: "page", title: "C", preBlock: null, roots: ["c1"], format: "md", readOnly: false, guide: false, ...pageNow() },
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
      a1: { id: "a1", raw: "A1", collapsed: false, parent: null, page: "A", children: [], ...blockNow() },
      a2: { id: "a2", raw: "A2", collapsed: false, parent: null, page: "A", children: ["ak2"], ...blockNow() },
      ak2: { id: "ak2", raw: "AK2", collapsed: false, parent: "a2", page: "A", children: [], ...blockNow() },
    };
    const pages: FeedPage[] = [
      { name: "A", kind: "page", title: "A", preBlock: null, roots: ["a1", "a2"], format: "md", readOnly: false, guide: false, ...pageNow() },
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

  describe.each<EditorKind>(["textarea", "cm6"])("open %s editor across a graph-rewrite freeze (F1)", (kind) => {
    useEditorKind(kind);

    it("stays editable and focused across freeze and thaw so typing again lands in the block", () => {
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
        expect(editor.kind).toBe(kind);
        editor.focus();
        editor.select(5);
        editor.type(" one");
        expect(editor.value()).toBe("Draft one");
        expect(node("e1")?.raw).toBe("Draft one");
        expect(document.activeElement).toBe(editor.element);

        const release = tryFreezeGraphRewrite()!;
        try {
          expect(editor.isReadOnly()).toBe(false);
          if (kind === "cm6") expect(editor.element.getAttribute("contenteditable")).toBe("true");
          expect(document.activeElement).toBe(editor.element);
          expect(editingId()).toBe("e1");
        } finally {
          release();
        }

        expect(editor.isReadOnly()).toBe(false);
        expect(document.activeElement).toBe(editor.element);
        editor.type(" two");
        expect(editor.value()).toBe("Draft one two");
        expect(node("e1")?.raw).toBe("Draft one two");
      } finally {
        dispose();
      }
    });
  });

  it("comment reply composer stays mounted and focused across a graph-rewrite freeze and submits after thaw (F1)", () => {
    resetCommentAuthorNameForTests("Tester");
    persistCommentMarginHidden(false);
    const commentRaw = "Comment\ntine.quote:: words";
    const commentProps = blockRegions(commentRaw, "md").properties.filter((p) => p.primary).map((p): [string, string] => [p.key, p.value]);
    loadSingle({
      name: "CommentFreeze", title: "CommentFreeze", kind: "page", format: "md", pre_block: null,
      blocks: [{
        id: "p", raw: "some words", collapsed: false,
        children: [{ id: "c", raw: commentRaw, collapsed: false, children: [], properties: commentProps }],
      }],
    });
    const host = document.createElement("div");
    document.body.append(host);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.classList.contains("comment-surface") ? 1400 : 0;
    });
    const dispose = render(() => <CommentSurface page={loadedPage("CommentFreeze")}><BlockList ids={["p"]} /></CommentSurface>, host);
    try {
      const draft = host.querySelector<HTMLTextAreaElement>("textarea.comment-reply-draft")!;
      expect(draft).not.toBeNull();
      draft.focus();
      draft.value = "Half";
      draft.dispatchEvent(new Event("input", { bubbles: true }));
      expect(document.activeElement).toBe(draft);

      const release = tryFreezeGraphRewrite()!;
      try {
        expect(draft.isConnected).toBe(true);
        expect(host.querySelector("textarea.comment-reply-draft")).toBe(draft);
        expect(document.activeElement).toBe(draft);
        expect(draft.value).toBe("Half");
      } finally {
        release();
      }

      expect(host.querySelector("textarea.comment-reply-draft")).toBe(draft);
      expect(document.activeElement).toBe(draft);
      draft.value = "Half reply";
      draft.dispatchEvent(new Event("input", { bubbles: true }));
      draft.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
      const replies = node("c")?.children ?? [];
      expect(replies).toHaveLength(1);
      expect(node(replies[0])?.raw).toContain("Half reply");
    } finally {
      dispose();
    }
  });
});

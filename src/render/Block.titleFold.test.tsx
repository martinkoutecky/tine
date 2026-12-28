import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { activateInPageFindIndex, closeInPageFind, openInPageFind, setInPageFindQuery } from "../inpageFind";
import { PageView } from "./Page";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { resetStore, node, setCollapsedTrees } from "../document";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import type { GraphMeta, PageDto } from "../types";
import { Block } from "./BlockView";
import { endEdit } from "../document/editorController";
import { editorIn } from "../tests/editorDriver";

beforeAll(async () => { await initParser(); });
afterEach(() => { setGraphMeta(null); resetStore(); document.body.innerHTML = ""; });

const option = (on: boolean) => setGraphMeta({ ...GRAPH_CONFIG_DEFAULTS, block_title_collapse: on } as GraphMeta);
function draw(raw: string, format: "md" | "org" = "md") {
  loadSingle({ name: "Title", kind: "page", title: "Title", pre_block: null, format,
    blocks: [{ id: "t", raw, collapsed: raw.includes("collapsed"), children: [] }] } as PageDto);
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <Block id="t" />, root);
  return { root, dispose, text: () => root.querySelector(".block-content")!.textContent ?? "",
    arrow: () => root.querySelector<HTMLElement>(".collapse-toggle.has-children") };
}

describe("title folding (:outliner/block-title-collapse-enabled?)", () => {
  for (const [format, raw] of [["md", "first line\nhidden body"], ["md", "TODO first line\nid:: 66666666-6666-6666-6666-666666666666\nhidden body"],
    ["org", "* first line\nhidden body"], ["org", "first line\n:PROPERTIES:\n:id: 66666666-6666-6666-6666-666666666666\n:END:\nhidden body"]] as const) {
    it(`shows only the first line when folded, and writes the usual fold (${format}: ${raw.split("\n")[0]})`, () => {
      option(true);
      const view = draw(raw, format);
      try {
        expect(view.text()).toContain("hidden body");
        view.arrow()!.click();
        expect(view.text()).toContain("first line");
        expect(view.text()).not.toContain("hidden body");
        expect(node("t").collapsed).toBe(true);
        expect(node("t").raw).toContain(format === "md" ? "collapsed:: true" : ":collapsed: true");
        view.arrow()!.click();
        expect(view.text()).toContain("hidden body");
        expect(node("t").collapsed).toBe(false);
      } finally { view.dispose(); }
    });
  }

  it("the fold commands fold it too", () => {
    option(true);
    const view = draw("first\nbody");
    try {
      setCollapsedTrees(["t"], true);
      expect(view.text()).not.toContain("body");
    } finally { view.dispose(); }
  });

  for (const [why, raw] of [["one line", "only line"], ["only hidden properties", "only line\ncollapsed:: true"],
    ["only an id", "only line\nid:: 66666666-6666-6666-6666-666666666666"], ["code first", "```\ncode\n```"],
    ["quote first", "> quote\nmore"], ["table first", "| a |\n| b |"]] as const) {
    it(`has no arrow: ${why}`, () => {
      option(true);
      const view = draw(raw);
      try { expect(view.arrow()).toBeNull(); } finally { view.dispose(); }
    });
  }

  it("keeps a body holding a query shown", () => {
    option(true);
    const view = draw("title\ncollapsed:: true\n{{query (task TODO)}}\nmore text");
    try { expect(view.text()).toContain("more text"); } finally { view.dispose(); }
  });

  it("Find opens the folded text it stops in, and folds it again on closing from elsewhere", async () => {
    option(true);
    resetPaneLayoutToSingle();
    const view = { raw: "first line\ncollapsed:: true\nhidden needle" };
    loadSingle({ name: "Title", kind: "page", title: "Title", pre_block: null, format: "md",
      blocks: [{ id: "t", raw: view.raw, collapsed: true, children: [] }, { id: "o", raw: "other", collapsed: false, children: [] }] } as PageDto);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Title", pageKind: "page" });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <PageView />, root);
    const tick = async () => { for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0)); };
    try {
      await tick();
      expect(root.textContent).not.toContain("hidden needle");
      openInPageFind();
      setInPageFindQuery("needle");
      await tick();
      activateInPageFindIndex(0);
      await tick();
      expect(root.textContent).toContain("hidden needle");
      expect(node("t").raw).toBe(view.raw);
      setInPageFindQuery("other");
      await tick();
      activateInPageFindIndex(0);
      await tick();
      closeInPageFind({ restoreFocus: false });
      await tick();
      expect(root.textContent).not.toContain("hidden needle");
    } finally { dispose(); resetTabsToJournals(); vi.restoreAllMocks(); }
  });

  // jsdom draws nothing: here every line of text is 20 high and each character 10 wide, a property row below the title.
  function layOut(root: HTMLElement) {
    const leaves = () => {
      const all: Text[] = [], walker = document.createTreeWalker(root.querySelector(".block-content")!, 4);
      while (walker.nextNode()) if (walker.currentNode.textContent!.trim()) all.push(walker.currentNode as Text);
      return all;
    };
    const lineOf = (el: Node) => (el.parentElement!.closest("[data-property]") ? 1 : 0);
    vi.spyOn(root.querySelector(".block-content")!, "getBoundingClientRect").mockImplementation(() =>
      new DOMRect(0, 0, 1000, 20 * (1 + Math.max(...leaves().map(lineOf)))));
    vi.spyOn(Range.prototype, "getClientRects").mockImplementation(function (this: Range) {
      const rects: DOMRect[] = [];
      for (const leaf of leaves()) {
        if (!this.intersectsNode(leaf)) continue;
        const from = this.startContainer === leaf ? this.startOffset : 0, to = this.endContainer === leaf ? this.endOffset : leaf.length;
        const before = leaves().filter(l => lineOf(l) === lineOf(leaf)).slice(0, leaves().filter(l => lineOf(l) === lineOf(leaf)).indexOf(leaf)).reduce((n, l) => n + l.length, 0);
        rects.push(new DOMRect((before + from) * 10, lineOf(leaf) * 20, (to - from) * 10, 20));
      }
      return rects as unknown as DOMRectList;
    });
  }
  for (const [format, raw, y, want] of [
    ["md", "first line\ncollapsed:: true\nhidden body\nmore", 10, "first line"],
    ["md", "first line\ncollapsed:: true\nhidden body\nmore", 200, "first line"],
    ["org", "first line\n:PROPERTIES:\n:collapsed: true\n:END:\nhidden body", 10, "first line"],
    ["md", "first line\ncolour:: red\ncollapsed:: true\nhidden body", 10, "first line"],
    ["md", "first line\ncolour:: red\ncollapsed:: true\nhidden body", 30, "first line\ncolour:: red"],
  ] as const) for (const on of [".block-content", ".block-content-wrapper"]) {
    it(`a press beside or below a folded title is at the end of what is drawn (${format}, ${on}, ${y}: ${raw.split("\n")[1]})`, async () => {
      option(true);
      const view = draw(raw, format);
      Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
      try {
        node("t").collapsed || view.arrow()!.click();
        expect(view.text()).not.toContain("hidden body");
        layOut(view.root);
        const at = { bubbles: true, cancelable: true, button: 0, clientX: 900, clientY: y };
        view.root.querySelector(on)!.dispatchEvent(new MouseEvent("mousedown", at));
        window.dispatchEvent(new MouseEvent("mouseup", at));
        vi.restoreAllMocks();
        const editor = editorIn(view.root);
        expect(editor.value()).toContain("hidden body");
        expect(editor.value().slice(0, editor.selection()[0])).toBe(want);
      } finally { vi.restoreAllMocks(); endEdit("page-navigation"); view.dispose(); }
    });
  }

  it("changes nothing with the option off", () => {
    option(false);
    const view = draw("first line\ncollapsed:: true\nhidden body");
    try {
      expect(view.arrow()).toBeNull();
      expect(view.text()).toContain("hidden body");
    } finally { view.dispose(); }
  });
});

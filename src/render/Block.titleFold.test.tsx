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

beforeAll(async () => { await initParser(); });
afterEach(() => { setGraphMeta(null); resetStore(); document.body.innerHTML = ""; });

const option = (on: boolean) => setGraphMeta({ ...GRAPH_CONFIG_DEFAULTS, block_title_collapse: on } as GraphMeta);
function draw(raw: string, format: "md" | "org" = "md") {
  loadSingle({ name: "Title", kind: "page", title: "Title", pre_block: null, format,
    blocks: [{ id: "t", raw, collapsed: false, children: [] }] } as PageDto);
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

  it("changes nothing with the option off", () => {
    option(false);
    const view = draw("first line\ncollapsed:: true\nhidden body");
    try {
      expect(view.arrow()).toBeNull();
      expect(view.text()).toContain("hidden body");
    } finally { view.dispose(); }
  });
});

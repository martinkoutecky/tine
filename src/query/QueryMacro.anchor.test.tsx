import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { editorIn } from "../tests/editorDriver";
import { openCalmQuery } from "../tests/calmQueryActions";
// GH #615 current-base verification. The shared Rust printer's anchor round-trip
// is pinned by an_anchor_the_og_form_would_lose_is_not_og_expressible.
// These boundary fixtures exercise the actual builder/save/render interaction;
// jsdom's dev-preview backend does not implement the native query engine.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { doc, setDoc } from "../document/model";
import { resetStore } from "../document";
import { editingId, startEditing } from "../document/editorController";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { resetQueryTextOpenForTests } from "../prefs/navSettings";
import type { ParsedQuery } from "./queryIr";
import { blockRunResult } from "../tests/queryReadingsTestkit";

// These component fixtures do not bind a page host. Their source edits update
// the working set; native coverage exercises actual publication and the epoch
// suite separately pins refusal while publication is pending.
const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null, markDirty: vi.fn(), persistTransfer: vi.fn(async () => true) }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : key === "persistTransfer" ? saveFixture.persistTransfer : saveFixture.actual?.[key as string],
  has: () => true,
}));
beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await initParser();
});
beforeEach(() => {
  resetQueryTextOpenForTests(false);
  // Exact empty-query fixtures, rather than a second parser or printer.
  const empty = (anchor: "block" | "page"): ParsedQuery => ({
    query: { anchor, filter: { kind: "and", items: [] }, source: { kind: "builder" } }, view: {},
  });
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (text) => {
    if (text.trim() === "@block") return empty("block");
    if (text.trim() === "" || text.trim() === "@page") return empty("page");
    throw new Error(`Unexpected empty-query fixture: ${text}`);
  });
  vi.spyOn(backend(), "printQuery").mockImplementation(async (query, _view, dialect) => {
    if (dialect === "og" && query.anchor === "page") return "";
    return query.anchor === "block" ? "@block" : "@page";
  });
  vi.spyOn(backend(), "queryOgExpressible").mockImplementation(async (query) => query.anchor === "page");
  vi.spyOn(backend(), "queryRun").mockImplementation(async (query) => query.anchor === "block"
    ? { rev: "0", answer: blockRunResult([{ page: "Sheet", kind: "page", blocks: [
      { id: "witness", raw: "Block result witness", collapsed: false, children: [] },
    ], ...readNow() }]) }
    : { rev: "0", answer: { anchor: "page", pages: [{ name: "Page result witness", kind: "page", path: "pages/Witness.md", properties: [] }],
      total: 1, exceeded: false, diagnostics: [], report: { supported: true, ran: [], ignored: [] } } });
});
afterEach(() => {
  clearTransientLayersForTest();
  vi.restoreAllMocks();
  resetSharedQueryResultsForTests();
  resetStore();
  document.body.replaceChildren();
});

for (const entry of ["slash command", "existing OG query", "existing TQL query"] as const) {
  it(`GH #615: ${entry} switches pages to blocks and back, saving and rerendering the chosen unit`, async () => {
    setDoc({ byId: {
      query: { id: "query", raw: entry === "slash command" ? "/query" : entry === "existing OG query" ? "{{query }}" : "{{tine-query @page}}",
        parent: null, children: [], page: "Sheet", collapsed: false, ...blockNow() },
    }, pages: [{ name: "Sheet", title: "Sheet", kind: "page", roots: ["query"], preBlock: null,
      format: "md", readOnly: false, guide: false, ...pageNow() }], feed: ["Sheet"], loaded: true });
    if (entry === "slash command") startEditing("query", 6);
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <Block id="query" />, host);
    try {
      if (entry === "slash command") {
        const editor = editorIn(host);
        editor.focus();
        editor.select(6, 6);
        editor.reportInput({ bubbles: true, inputType: "insertText", data: "y" });
        const command = await vi.waitFor(() => {
          const item = [...document.querySelectorAll<HTMLElement>(".autocomplete .ac-item")]
            .find(item => item.querySelector(".ac-label")?.textContent === "Query");
          expect(item).toBeDefined();
          return item!;
        });
        command.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
        await vi.waitFor(() => expect(editingId()).toBeNull());
      } else {
        await vi.waitFor(() => expect(host.querySelector(".qc-actions summary")).not.toBeNull());
        await openCalmQuery(host);
      }
      await vi.waitFor(() => expect(document.querySelector(".qs-anchor-button")?.textContent).toContain("pages"));
      for (const [unit, witness] of [["blocks", "Block result witness"], ["pages", "Page result witness"]] as const) {
        document.querySelector<HTMLButtonElement>(".qs-anchor-button")!.click();
        const option = [...document.querySelectorAll<HTMLElement>(".qs-option")]
          .find(item => item.textContent?.trim().startsWith(unit) && !item.textContent?.includes("pages and blocks"));
        expect(option).toBeDefined();
        option!.click();
        await vi.waitFor(() => expect(doc.byId.query.raw).toBe(unit === "blocks" ? "{{tine-query @block}}" : "{{tine-query @page}}"));
        await vi.waitFor(() => expect(host.querySelector(".qs-sheet")?.textContent?.toLowerCase()).toContain(unit));
        await vi.waitFor(() => expect(host.querySelector(unit === "pages" ? ".query-page-link" : ".query-group")?.textContent).toContain(witness));
      }
    } finally { dispose(); }
  });
}

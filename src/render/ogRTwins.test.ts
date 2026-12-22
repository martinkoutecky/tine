import { beforeAll, expect, it, vi } from "vitest";
import { loadBrowserCore } from "../interface/browserCore";
import { facetsOf, clearSeededFacets } from "../text/facets";
import { clearParseCache, parseCacheStats, initParser } from "../text/parse";
import { loadSingle } from "../document/workingSet";
import { resetStore, orderedListMarker } from "../document";
import type { PageDto } from "../types";
import * as parserWasm from "../interface/wasm/lsdoc_wasm.js";

vi.mock("../interface/wasm/lsdoc_wasm.js", { spy: true });

beforeAll(initParser);

it.each(["md", "org"] as const)("keeps parser-owned numbering on loaded %s rows without parsing them in the window", async format => {
  const { BrowserGraph } = await loadBrowserCore();
  const keys = ["\uFEFFlogseq.order-list-type", "\u0085logseq.order-list-type", "logseq.order_list_type"];
  const source = keys.map(key => format === "md" ? `- item\n  ${key}:: number` : `* item\n:PROPERTIES:\n:${key}: number\n:END:`).join("\n") + "\n";
  const graph = new BrowserGraph([`pages/Steps.${format}`], [new TextEncoder().encode(source)]);
  try {
    const page = JSON.parse(graph.get_page_json("Steps")) as PageDto;
    clearParseCache();
    const before = parseCacheStats();
    vi.clearAllMocks();
    loadSingle(page);
    const calls = Object.entries(parserWasm).flatMap(([name, fn]) =>
      vi.isMockFunction(fn) ? fn.mock.calls.map(() => name) : []);
    // One fold per spelling this graph had not shown yet; no block is parsed.
    expect(calls).toEqual([...keys.map(() => "fold_property_keys"), "page_identity_key"]);
    expect(page.blocks.map(block => orderedListMarker(block.id))).toEqual([null, "1", "2"]);
    expect(parseCacheStats()).toEqual(before);
    clearSeededFacets();
    expect(page.blocks.map(block => facetsOf(block.raw, format).ownNumbered === true)).toEqual([false, true, true]);
  } finally {
    resetStore();
    graph.free();
  }
});

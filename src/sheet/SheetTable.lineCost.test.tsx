import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { resetStore, setRaw } from "../document";
import { setDoc, type Node } from "../document/model";
import { Block } from "../render/BlockView";
import { facetsOf, seedFacets } from "../text/facets";
import { clearParseCache } from "../text/parse";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";

vi.mock("../interface/wasm/lsdoc_wasm.js", { spy: true });

afterEach(() => {
  resetStore();
  vi.unstubAllGlobals();
});

it.each(["eager", "deferred"])("keeps the %s WebAssembly call budget for a 1,000-row table", (mode) => {
  if (mode === "deferred") vi.stubGlobal("IntersectionObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
  const raws = ["plain", "TODO [#A] task", "## Heading", "[[Link]]", "Tags #tag", "עברית", "body\nowner:: author"];
  const ids = Array.from({ length: 1_000 }, (_, i) => `row-${i}`);
  const byId: Record<string, Node> = {};
  const node = (id: string, raw: string, parent: string | null, children: string[] = []): Node =>
    ({ id, raw, parent, children, collapsed: false, page: "Probe", ...blockNow() });
  byId.table = node("table", "Table\ntine.view:: table", null, ids);
  for (const [i, id] of ids.entries()) {
    const raw = `${raws[i % raws.length]} ${i}`;
    byId[id] = node(id, raw, "table");
    seedFacets(raw, "md", facetsOf(raw, "md"));
  }
  setDoc({
    byId, feed: ["Probe"], loaded: true,
    pages: [{ name: "Probe", kind: "page", title: "Probe", preBlock: null, roots: ["table"], format: "md", readOnly: false, guide: false, ...pageNow() }],
  });
  clearParseCache();
  const counts = () => Object.entries(wasm).reduce((total, [name, value]) =>
    total + (name !== "default" && vi.isMockFunction(value) ? value.mock.calls.length : 0), 0);
  const root = document.createElement("div");
  document.body.appendChild(root);
  vi.clearAllMocks();
  const dispose = render(() => <Block id="table" />, root);
  try {
    expect(root.querySelectorAll(".sheet-title-cell")).toHaveLength(200);
    // One call per drawn row asks the core which of its lines show (1.4 us each), one-line rows included.
    // Three or four more fold the property keys the table asks about, whatever its row count.
    expect(counts()).toBeLessThanOrEqual(mode === "eager" ? 698 : 270);
    expect(vi.mocked(wasm.parse_block_bundle_json).mock.calls.length).toBeLessThanOrEqual(mode === "eager" ? 230 : 30);
    vi.clearAllMocks();
    setRaw(ids[0], "edited עברית");
    expect(root.querySelector(".sheet-title-cell")?.textContent).toContain("edited");
    expect(counts()).toBeLessThanOrEqual(mode === "eager" ? 3 : 2);
    expect(vi.mocked(wasm.parse_block_bundle_json).mock.calls.length).toBeLessThanOrEqual(mode === "eager" ? 1 : 0);
  } finally {
    dispose();
    root.remove();
  }
});

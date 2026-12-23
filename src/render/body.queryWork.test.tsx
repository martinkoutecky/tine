import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { AstBody } from "./body";
import { InlineText } from "./inline";
import { initParser } from "../text/parse";
import * as extents from "../text/queryMacro";
import * as reconciliation from "./queryItems";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";

vi.mock("../query/QueryMacro", () => ({ QueryMacro: () => <span>Query fixture</span> }));
beforeAll(initParser);
afterEach(() => vi.restoreAllMocks());
function observeRuns() {
  const bind = reconciliation.queryItems;
  const consumed = vi.fn((items: ReturnType<typeof bind>, nodes: Parameters<typeof items>[0]) => items(nodes));
  vi.spyOn(reconciliation, "queryItems").mockImplementation((raw, format) => {
    const items = bind(raw, format);
    return nodes => consumed(items, nodes);
  });
  return consumed;
}
it("does no query scanning or reconciliation for 1000 ordinary headings with an unknown macro", () => {
  const scan = vi.spyOn(extents, "queryMacroExtents");
  const reconcile = observeRuns();
  const native = vi.spyOn(wasm, "query_macro_extents_json");
  const raw = ["Introduction {{unknown x}}", ...Array.from({ length: 1000 }, (_, n) => `## Paragraph ${n} with some ordinary prose.`)].join("\n");
  const root = document.createElement("div");
  const dispose = render(() => <AstBody raw={raw} />, root);
  try {
    expect(root.textContent).toContain("Paragraph 999");
    expect(scan.mock.calls.length).toBe(0);
    expect(native).not.toHaveBeenCalled();
    expect(reconcile.mock.calls.length).toBe(0);
  } finally { dispose(); }
});
it.each([
  ["a paragraph", "Zoë {{unknown a,b}}"],
  ["marked text", "**Zoë {{unknown a,  b}}** {{unknown  c}}"],
  ["an empty last argument", "{{unknown a, }}"],
  ["a link's label", "[{{unknown a,b}}](https://example.test)"],
  ["a line with a query beside it", "{{unknown a,b}} {{query (task TODO)}} **{{unknown a,b}}**"],
])("shows an unresolved macro as it is written, in the block and in one drawn line: %s", (_where, raw) => {
  const written = raw.match(/\{\{unknown[^}]*\}\}/g);
  for (const format of ["md", "org"] as const) for (const draw of [() => <AstBody raw={raw} format={format} />, () => <InlineText text={raw} format={format} />]) {
    const root = document.createElement("div");
    const dispose = render(draw, root);
    try { expect(root.textContent!.match(/\{\{unknown[^}]*\}\}/g), format).toEqual(written); } finally { dispose(); }
  }
});
it("scans a raw value once and reconciles only parser-confirmed query flows", () => {
  const scan = vi.spyOn(extents, "queryMacroExtents");
  const reconcile = observeRuns();
  const native = vi.spyOn(wasm, "query_macro_extents_json");
  const raw = ['{{query (task TODO) {:title "One"}}}', ...Array.from({ length: 1000 }, (_, n) => `## Paragraph ${n} with some ordinary prose.`), '## {{query (task DONE) {:title "Two"}}}'].join("\n");
  const root = document.createElement("div");
  const dispose = render(() => <AstBody raw={raw} />, root);
  try {
    expect(root.textContent?.split("Query fixture")).toHaveLength(3);
    expect(scan.mock.calls.length).toBe(1);
    expect(native).toHaveBeenCalledExactlyOnceWith(raw);
    expect(reconcile.mock.calls.length).toBe(2);
  } finally { dispose(); }
});
it("walks a text once for all its macros, also beside a query", () => {
  const point = String.prototype.codePointAt;
  const steps = (n: number, line = "") => {
    let taken = 0;
    const raw = `${`${line}{{unknown a,b}} `.repeat(n)}{{query (task TODO)}}`, root = document.createElement("div");
    const spy = vi.spyOn(String.prototype, "codePointAt").mockImplementation(function (this: string, at) { taken++; return point.call(this, at!); });
    const dispose = render(() => <AstBody raw={raw} />, root);
    spy.mockRestore();
    try { expect(root.textContent!.split("{{unknown a,b}}")).toHaveLength(n + 1); } finally { dispose(); }
    return taken / raw.length;
  };
  expect(steps(400)).toBeLessThan(2 * steps(50));
  expect(steps(400, "\n## ")).toBeLessThan(2 * steps(50, "\n## "));
});

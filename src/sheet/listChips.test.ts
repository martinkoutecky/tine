// The chips of a list-typed property cell against the items the query side counts.
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { loadBrowserCore } from "../interface/browserCore";
import { initParser } from "../text/parse";
import { cellView } from "./cellPresentation";

let core: Awaited<ReturnType<typeof loadBrowserCore>>;
let graph: InstanceType<Awaited<ReturnType<typeof loadBrowserCore>>["BrowserGraph"]>;
const enc = new TextEncoder();
const values = ["[[a, b]], c", "x, y", "[[a, b]]", "x, x", "x, X", "#a, b", "a，b", "[[a]] d, e"];
beforeAll(async () => {
  await initParser();
  core = await loadBrowserCore();
  const md = values.map((v, i) => `- row${i}\n  k:: ${v}`).join("\n") + "\n";
  graph = new core.BrowserGraph(["pages/A.md", "logseq/config.edn"], [enc.encode(md), enc.encode("{:property/separated-by-commas #{:k}}")], JSON.stringify({ editable: false }));
});
afterAll(() => graph.free());
// What the query side counts: a block `k:: V` matches atom_count = N for exactly one N.
const counted = (value: string): number | null => {
  const row = values.indexOf(value);
  for (let n = 0; n <= 4; n++) {
    const filter = { kind: "and", items: [
      { kind: "leaf", leaf: { kind: "attr", attr: "content", op: "like", value: { kind: "text", text: `row${row}%` } } },
      { kind: "leaf", leaf: { kind: "rel", rel: "props", quant: "any", pred: { kind: "and", items: [
        { kind: "leaf", leaf: { kind: "attr", attr: "key", op: "eq", value: { kind: "text", text: "k" } } },
        { kind: "leaf", leaf: { kind: "attr", attr: "atom_count", op: "eq", value: { kind: "number", number: n } } }] } } },
    ] };
    const query = { anchor: "block", filter, source: { kind: "builder" }, diagnostics: [] };
    if (JSON.parse(graph.query_run_json(JSON.stringify(query), "{}", undefined)).answer.total > 0) return n;
  }
  return null;
};
const chips = (value: string) => {
  const view = cellView("prop:k", "list", { text: value, raw: value }, "md");
  return view.k === "chips" ? view.values : [];
};

describe("a list cell shows the items the query counts", () => {
  it.each(values)("%s", (value) => {
    expect(chips(value)).toHaveLength(counted(value)!);
  });
  it("a quoted value is one piece of text, not items", () => {
    expect(cellView("prop:k", "list", { text: '"a, b"', raw: '"a, b"' }, "md")).toEqual({ k: "inline", text: '"a, b"' });
  });
  it("a page name with a comma is one item", () => {
    expect(chips("[[a, b]], c")).toEqual(["a, b", "c"]);
  });
});

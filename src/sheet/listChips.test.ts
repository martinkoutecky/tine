// The chips of a list-typed property cell against the items the query side counts.
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { loadBrowserCore } from "../interface/browserCore";
import { initParser } from "../text/parse";
import { cellView } from "./cellPresentation";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";

let core: Awaited<ReturnType<typeof loadBrowserCore>>;
let graph: InstanceType<Awaited<ReturnType<typeof loadBrowserCore>>["BrowserGraph"]>;
const enc = new TextEncoder();
const values = ["[[a, b]], c", "x, y", "[[a, b]]", "x, x", "x, X", "#a, b", "a，b", "[[a]] d, e"];
beforeAll(async () => {
  await initParser();
  setGraphMeta({ linkable_property_keys: ["alias", "aliases", "tags", "k"] } as GraphMeta);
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
const chips = (value: string, key = "k") => {
  const view = cellView(`prop:${key}`, "list", { text: value, raw: value }, "md");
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
  it("a comma-separated key with no name in its value shows the value whole", () => {
    expect(cellView("prop:k", "list", { text: "**urgent**", raw: "**urgent**" }, "md")).toEqual({ k: "inline", text: "**urgent**" });
  });
});

// A list column over a key the graph does not list as comma-separated: the sheet alone calls it a list.
describe("a list cell of any other key shows every comma item", () => {
  it.each([
    ["**urgent**, later", ["**urgent**", "later"]],
    ["((65f0c1d2-0000-4000-8000-000000000001)), notes", ["((65f0c1d2-0000-4000-8000-000000000001))", "notes"]],
    ["[docs](https://x.org), draft", ["[docs](https://x.org)", "draft"]],
    ["`npm`, yarn", ["`npm`", "yarn"]],
    ["foo **bar** baz, q", ["foo **bar** baz", "q"]],
    ["Red, red, Red", ["Red", "red", "Red"]],
    ["https://x.org, draft", ["https://x.org", "draft"]],
  ])("%s", (value, items) => {
    expect(chips(value, "items")).toEqual(items);
  });
  it("a quoted value is one piece of text there too", () => {
    expect(cellView("prop:items", "list", { text: '"a, b"', raw: '"a, b"' }, "md")).toEqual({ k: "inline", text: '"a, b"' });
  });
});

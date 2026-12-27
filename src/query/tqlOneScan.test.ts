// What the user gets for the text of a TQL query, through the browser core: which
// characters are a string, a page name, a comment, a switched-off line or code.
import { afterAll, beforeAll, expect, it } from "vitest";
import { loadBrowserCore } from "../interface/browserCore";

let core: Awaited<ReturnType<typeof loadBrowserCore>>;
let graph: InstanceType<Awaited<ReturnType<typeof loadBrowserCore>>["BrowserGraph"]>;
const enc = new TextEncoder();
const files: [string, string][] = [
  ["pages/A.md", ["- one [[@John]]", "- two #report-7d", "- three [[Plan +3m]]", "- TODO four [[Martin's notes]]",
    "- DONE five [[Martin's notes]]", "- six #foo", "- seven [[a b]]", "- eight #it's"].join("\n") + "\n"],
  ["journals/2026_01_05.md", "- j\n"],
  ["logseq/config.edn", "{}"],
];
beforeAll(async () => {
  core = await loadBrowserCore();
  graph = new core.BrowserGraph(files.map(([p]) => p), files.map(([, t]) => enc.encode(t)), JSON.stringify({ editable: false }));
});
afterAll(() => graph.free());

type Filter = { kind: string; items?: Filter[]; inner?: Filter };
const read = (text: string, dialect = "tql") => {
  const parsed = JSON.parse(graph.parse_query_json(text, dialect, undefined));
  const rows = (() => {
    try { return JSON.parse(graph.query_run_json(JSON.stringify(parsed.query), JSON.stringify(parsed.view ?? {}), undefined)).answer.total as number; }
    catch { return -1; }
  })();
  return { filter: parsed.query.filter as Filter, messages: (parsed.query.diagnostics as { message: string }[]).map((d) => d.message), rows };
};
const kinds = (f: Filter, out: string[] = []): string[] => { out.push(f.kind); f.items?.forEach((x) => kinds(x, out)); if (f.inner) kinds(f.inner, out); return out; };
const names = (f: unknown, out: string[] = []): string[] => {
  if (Array.isArray(f)) f.forEach((x) => names(x, out));
  else if (f && typeof f === "object") {
    const o = f as Record<string, unknown>;
    if (o.attr === "name" && o.op === "eq" && (o.value as { text?: string })?.text !== undefined) out.push((o.value as { text: string }).text);
    Object.values(o).forEach((x) => names(x, out));
  }
  return out;
};

// An apostrophe in a page name or a comment pairs with a later quote.
it("a page name with an apostrophe keeps the switched-off row below it", () => {
  const r = read("[[Martin's notes]]\n-- and task = 'TODO'");
  expect(kinds(r.filter)).toContain("off");
});
it("an apostrophe in a trailing comment keeps the next switched-off row", () => {
  const r = read("task = 'TODO' -- don't show done\n-- or task = 'DONE'");
  expect(kinds(r.filter)).toContain("off");
  expect(r.messages).toEqual([]);
});
it("control: without the apostrophe the off row is kept", () => {
  expect(kinds(read("[[Martins notes]]\n-- and task = 'TODO'").filter)).toContain("off");
});
// A name or a comment is no code.
it.each(["[[@John]]", "#@John", "@block and [[@John]]", "[[John]] -- ask @bob"])("%s means the page, with no message", (text) => {
  const r = read(text);
  expect(r.messages).toEqual([]);
});
it("[[@John]] finds the block that links it", () => { expect(read("[[@John]]").rows).toBe(1); });
it("control: an @ in a string is not an anchor", () => { expect(read("content = '@x'").messages).toEqual([]); });
it.each(["#report-7d", "[[Plan +3m]]", "task = 'TODO' -- since -7d"])("%s is no date", (text) => {
  expect(read(text).messages).toEqual([]);
});
it("#report-7d finds its block", () => { expect(read("#report-7d").rows).toBe(1); });
it("control: an unquoted date is still refused", () => {
  expect(read("@page and day > -7d").messages.join(" ")).toMatch(/relative date/);
});
// A name is a value where a value stands.
it("a range of two journal links is read like a range of two strings", () => {
  const a = read("@page and day between [[2026-01-01]] and [[2026-01-31]]");
  const b = read("@page and day between '2026-01-01' and '2026-01-31'");
  expect(a.messages).toEqual([]);
  expect(a.rows).toBe(b.rows);
});
it.each(["@page and name = ([[A]])"])("%s names a value", (text) => { expect(read(text).messages).toEqual([]); });
it("control: the in-list works", () => { expect(read("@page and name in ([[A]], [[B]])").messages).toEqual([]); });
// A tag ends where it ends in a block.
it("#foo. is the tag foo", () => { expect(names(read("#foo.").filter)).toEqual(["foo"]); });
it("#[[a b]] is the page 'a b'", () => { expect(names(read("#[[a b]]").filter)).toEqual(["a b"]); });
it("control: a tag closes a group at ')'", () => { expect(names(read("(#foo)").filter)).toEqual(["foo"]); });
it("control: a dotted tag keeps its dot inside", () => { expect(names(read("#foo.bar").filter)).toEqual(["foo.bar"]); });
// The macro's end and its options come from the same reading.
it("a macro whose query has an apostrophe in a tag or a comment is still a macro", () => {
  for (const raw of ["{{tine-query #it's and task = 'TODO'}} x", "{{tine-query task = 'TODO' -- it's}} x", "{{tine-query task = 'TODO' /* it's */}} x"]) {
    expect(JSON.parse(core.query_macro_extents_json(raw)), raw).toHaveLength(1);
  }
});
it("an options map after a tag with an apostrophe is split off", () => {
  expect(read("#it's {:limit 5}", "macro_tql").messages).toEqual([]);
});
it("control: an apostrophe in [[ ]] is fine", () => {
  expect(JSON.parse(core.query_macro_extents_json("{{tine-query [[Martin's notes]]}}"))).toHaveLength(1);
});

// The path the pane and Find take: the text is read, switched to pages, and every row is still there.
it("a switched-off row without a connector stands between two conditions", () => {
  const r = read("task = 'TODO'\n-- don't care\nor [[a b]]");
  expect(r.messages).toEqual(["`don't care` does not parse"]);
  expect(kinds(r.filter).filter((kind) => kind === "off")).toHaveLength(1);
  expect(r.rows).toBe(2);
});
it("the text for pages keeps the rows switched off for blocks", () => {
  const r = read("@page\nand [[Martin's notes]]\n-- and task = 'TODO'\n--\n-- and [[@John]]");
  expect(kinds(r.filter).filter((kind) => kind === "off")).toHaveLength(2);
});
it("a name no page can have is an error with words", () => {
  for (const text of ["#", "[[]]", "[[ ]]", "#[[ ]]", "#a#b"]) expect(read(text).messages[0], text).toContain("names no page");
});
it("#it's names the page it names in a block", () => { expect(read("#it's and task = 'TODO'").messages).toEqual([]); expect(read("#it's").rows).toBe(1); });
it("a call with a bracket in a comment is marked and kept to its own end", () => {
  for (const call of ["any(blocks, true /* ) */)", "any(blocks, true /* ( */)", "any(blocks, true -- )\n)"]) {
    const { query } = JSON.parse(graph.parse_query_json(`${call} and task = 'TODO'`, "tql", undefined));
    expect(query.filter.items[0].text).toBe(call);
    expect(query.diagnostics[0].span).toEqual({ start: 0, end: call.length });
  }
});
it("an options map right after a tag is the map, and the tag its page", () => {
  const { query, options } = JSON.parse(graph.parse_query_json('#work{:title"Inbox"}', "macro_tql", undefined));
  expect(names(query.filter)).toEqual(["work"]);
  expect(JSON.stringify([query, options])).toContain("Inbox");
});
it("a switched-off row keeps its note, finished or not, through a save", () => {
  for (const note of ["/* keep this unfinished note", "/* note */", "-- ask Bob", "\n-- -- until the release"]) {
    const { query } = JSON.parse(graph.parse_query_json(`#a\n-- and #b ${note}`, "tql", undefined));
    const row = query.filter.items[1];
    expect(row.kind).toBe("off");
    expect(row.inner.text).toBe(`#b ${note}`.replace(" \n-- ", "\n"));
  }
});
// The macro ends where the document parser ends it, whatever the query holds.
const extentOf = (raw: string) => JSON.parse(core.query_macro_extents_json(raw))[0] as { end: number; name: string; argument: string };
it("a macro ends at its first closing braces, and the text behind it is the user's", () => {
  for (const [raw, after] of [
    ["{{tine-query #a and content = 'x}} it's KEEP }}", " it's KEEP }}"],
    ['{{tine-query #a {:title "a }} b"} }}', ' b"} }}'],
    ['{{query (task TODO) {:title "a }} b"}}}', ' b"}}}'],
  ]) {
    const { end, name, argument } = extentOf(raw);
    expect(raw.slice(end)).toBe(after);
    expect(read(argument, name === "query" ? "macro_query" : "macro_tql").messages).toEqual([expect.stringContaining("ends at the first `}}`")]);
  }
});
it("an open brace in a comment does not cost the query its title", () => {
  const { argument } = extentOf('{{tine-query #a -- { {:title "T"}}}');
  const { query } = JSON.parse(graph.parse_query_json(argument, "macro_tql", undefined));
  expect(query.diagnostics).toEqual([]);
  expect(query.source.og_options).toBe('{:title "T"}');
});

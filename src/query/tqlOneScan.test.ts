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
// A tag is one the block parser reads whole, or an error that keeps what was typed.
it.each([
  ["#foo.", "`.` is left over after the tag `#foo`: write `#[[foo.]]` or `#foo`"],
  ["#it's", "`'s` is left over after the tag `#it`: write `#[[it's]]` or `#it`"],
  ["#ns:b", "`:b` is left over after the tag `#ns`: write `#[[ns:b]]` or `#ns`"],
])("%s says what is left over, and the condition behind it is read", (tag, message) => {
  const r = read(`${tag} and task = 'TODO'`);
  expect(r.messages).toEqual([message]);
  expect(r.filter.items?.map((item) => item.kind)).toEqual(["raw", "leaf"]);
  expect(r.rows).toBe(0);
});
it.each([
  "#work:[[draft and task = 'TODO' and content = ']]'",
  "#work:[[draft and task = 'TODO' and [[b]]",
])("%s keeps the tag as typed and both conditions behind it", (text) => {
  const { items } = JSON.parse(graph.parse_query_json(text, "tql", undefined)).query.filter;
  expect(items).toHaveLength(3);
  expect(items[0].text).toBe("#work:[[draft");
  expect([...kinds(items[1]), ...kinds(items[2])]).toEqual(["leaf", "leaf"]);
});
it.each([["(#foo)", "foo"], ["#foo.bar", "foo.bar"], ["#[[a b]]", "a b"]])("control: %s is the page %s", (text, name) => {
  const r = read(text);
  expect(r.messages).toEqual([]);
  expect(names(r.filter)).toEqual([name]);
});
it("#it's keeps the switched-off row below it", () => {
  expect(kinds(read("#it's\n-- and task = 'TODO'").filter)).toContain("off");
});
// A condition Tine cannot read is in the tree as it was typed, never a made-up `false`.
it.each(["stat = 'x'", "content not like 5", "#foo. is null", "(#foo.) = 'x'", "content not regexp 5"])("%s is kept whole beside a good condition", (text) => {
  const { filter, rows } = read(`${text} and #foo`);
  expect(filter.items?.[0]).toMatchObject({ kind: "raw", text });
  expect(kinds(filter)).not.toContain("false");
  expect(rows).toBe(0);
});
it("a link left open does not take its end from a switched-off row", () => {
  expect(read("[[open\n-- and [[b]]").messages.join(" ")).toContain("never closed");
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
it("a call with a bracket in a comment is marked and kept to its own end", () => {
  for (const call of ["any(blocks, true /* ) */)", "any(blocks, true /* ( */)", "any(blocks, true -- )\n)"]) {
    const { query } = JSON.parse(graph.parse_query_json(`${call} and task = 'TODO'`, "tql", undefined));
    expect(query.filter.items[0].text).toBe(call);
    expect(query.diagnostics[0].span).toEqual({ start: 0, end: call.length });
  }
});
it("a switched-off row keeps its note, finished or not, through a save", () => {
  for (const note of ["/* keep this unfinished note", "/* note */", "-- ask Bob", "\n-- -- until the release"]) {
    const { query } = JSON.parse(graph.parse_query_json(`#a\n-- and #b ${note}`, "tql", undefined));
    const row = query.filter.items[1];
    expect(row.kind).toBe("off");
    expect(row.inner.text).toBe(`#b ${note}`.replace("\n-- ", ""));
  }
});
it("a switched-off row keeps the connector written on it, also above every condition", () => {
  const { filter } = read("-- #A\n--\n-- or #foo\n--\n-- and #it\nor [[a b]]");
  expect(kinds(filter).slice(0, 2)).toEqual(["or", "off"]);
  expect(filter.items?.map((item) => item.kind)).toEqual(["off", "and", "leaf"]);
});
it("a switched-off row below `not` leaves the condition after it as it is", () => {
  const r = read("not\n-- #archived\nand #foo");
  expect(r.messages).toEqual([]);
  expect(r.rows).toBe(1);
});

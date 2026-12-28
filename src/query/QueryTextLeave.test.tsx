// A query edited as text is saved when its box is left, whatever the way and also with a mistake in it.
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { openCalmQuery } from "../tests/calmQueryActions";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { backend, QueryPrintRefusedError } from "../interface/backend";
import { loadBrowserCore } from "../interface/browserCore";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { doc, setDoc } from "../document/model";
import { endEdit, redo, resetStore, setRaw, startEditing, tryFreezeGraphRewrite, undo } from "../document";
import { editorIn } from "../tests/editorDriver";
import { pendingAssetWrites } from "../document/assetWrites";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetQueryTextOpenForTests } from "../prefs/navSettings";
import { toasts } from "../toasts";

vi.mock("../document/host/wiring", async (actual) => ({ ...await actual<object>(), markDirty: vi.fn() }));

let graph: InstanceType<Awaited<ReturnType<typeof loadBrowserCore>>["BrowserGraph"]>;
let dispose = () => {};
beforeAll(async () => {
  await initParser();
  graph = new (await loadBrowserCore()).BrowserGraph([], [], JSON.stringify({ editable: false }));
});
afterAll(() => graph.free());
beforeEach(() => resetQueryTextOpenForTests(false));
afterEach(() => { dispose(); vi.restoreAllMocks(); resetSharedQueryResultsForTests(); resetStore(); document.body.innerHTML = ""; });

const FORMATS = ["md", "org"] as const;
const MACRO = "{{tine-query @block and task = 'TODO'}}";
const now = () => doc.byId.query.raw;
let answers: Promise<unknown> = Promise.resolve();

/** The block with its query opened as text. The real core reads; it has no printer here, so a stand-in gives the
 *  text itself, as the core does for a mistake (crates/tine-query/src/refused_tests.rs). */
async function open(raw = MACRO, format: "md" | "org" = "md") {
  setDoc({
    byId: { query: { id: "query", raw, collapsed: false, parent: null, page: "Sheet", children: [], ...blockNow() } },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["query"], format, readOnly: false, guide: false, ...pageNow() }],
    feed: ["Sheet"], loaded: true,
  });
  const host = backend();
  answers = Promise.resolve();
  vi.spyOn(host, "parseQuery").mockImplementation(async (text, dialect) => { await answers; return JSON.parse(graph.parse_query_json(text, dialect, undefined)); });
  vi.spyOn(host, "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
  vi.spyOn(host, "queryOgExpressible").mockResolvedValue(false);
  vi.spyOn(host, "printQuery").mockImplementation(async (query, _view, dialect, preserve) => {
    if (dialect === "tql_macro" && !preserve && query.diagnostics?.some((d) => !d.disabled)) throw new QueryPrintRefusedError("syntax", { kind: "syntax", message: "refused" });
    return (query.source as { original: string }).original;
  });
  const root = document.body.appendChild(document.createElement("div"));
  const stop = render(() => <Block id="query" />, root);
  let running = true;
  dispose = () => { if (running) { running = false; stop(); } };
  await openCalmQuery(root, "Edit as text");
  await vi.waitFor(() => expect(box().value).not.toBe(""));
  return root;
}
const box = () => document.querySelector<HTMLTextAreaElement>(".query-text-pane-input")!;
const press = (selector: string) => {
  const button = document.querySelector<HTMLButtonElement>(selector)!;
  // As a browser does: the press takes the focus unless it is prevented.
  if (button.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }))) button.focus();
  button.click();
};
function type(text: string) {
  box().focus();
  box().value = text;
  box().dispatchEvent(new Event("input", { bubbles: true }));
}
/** What closing Tine waits for before it lets the window go. */
const written = async () => { do await Promise.all(pendingAssetWrites()); while (pendingAssetWrites().length); };

const LEAVE: Record<string, () => void> = {
  "a click beside it or a Tab away": () => { const other = document.body.appendChild(document.createElement("button")); other.focus(); },
  Save: () => press(".query-text-pane-save"),
  "the gear": () => press(".qc-edit"),
  "another page": () => dispose(),
  "the end of the graph or of Tine": () => endEdit("graph-switch"),
};
const MISTAKES = ["@block and task =", "#a and", "stat = 'x' and #b"];

describe.each(FORMATS)("in %s", (format) => {
  it.each(Object.keys(LEAVE).flatMap((way) => MISTAKES.map((text) => [way, text] as const)))("%s keeps %j; one Undo brings the old text, Redo the new", async (way, text) => {
    await open(MACRO, format);
    type(text);
    expect(now()).toBe(MACRO);
    // At once, before the text was checked.
    LEAVE[way]();
    await written();
    expect(now()).toBe(`{{tine-query ${text}}}`);
    undo();
    expect(now()).toBe(MACRO);
    redo();
    expect(now()).toBe(`{{tine-query ${text}}}`);
  });

  it("what was kept opens again as typed, with its error, and the query shows the error and no result", async () => {
    const root = await open("{{tine-query @block and stat = 'x' and #b}}", format);
    expect(box().value).toBe("@block and stat = 'x' and #b");
    expect(document.querySelector(".query-text-pane-diagnostic-message")?.textContent).toContain("stat");
    await vi.waitFor(() => expect(root.querySelector(".query-block")?.getAttribute("aria-busy")).toBeNull());
  });

  it.each(["Escape", "Cancel"])("%s writes nothing", async (way) => {
    await open(MACRO, format);
    type("#a and");
    if (way === "Cancel") press(".query-text-pane-dismiss");
    else box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await written();
    expect(box()).toBeNull();
    expect(now()).toBe(MACRO);
    expect(undo()).toBe(false);
  });

  it("a box that was not changed writes nothing, also when Tine would spell the query otherwise", async () => {
    const raw = "{{tine-query   @block   and #a}}";
    await open(raw, format);
    LEAVE["a click beside it or a Tab away"]();
    dispose();
    await written();
    expect(now()).toBe(raw);
  });

  it("another change to the block stands, except in the query itself; Undo brings that back", async () => {
    await open(`one ${MACRO}`, format);
    type("#mine");
    setRaw("query", `one two ${MACRO}`);
    await vi.waitFor(() => expect(box().value).toBe("#mine"));
    setRaw("query", "one two {{tine-query #theirs}}");
    await vi.waitFor(() => expect(box().value).toBe("#mine"));
    LEAVE.Save();
    await written();
    expect(now()).toBe("one two {{tine-query #mine}}");
    undo();
    expect(now()).toBe("one two {{tine-query #theirs}}");
  });
});

it("a slow check does not lose the last letter, and the box shows the text meanwhile", async () => {
  await open();
  let answer!: () => void;
  answers = new Promise<void>((resolve) => { answer = resolve; });
  type("#ab");
  LEAVE["a click beside it or a Tab away"]();
  expect(pendingAssetWrites()).toHaveLength(1);
  expect(box().value).toBe("#ab");
  answer();
  await written();
  expect(now()).toBe("{{tine-query #ab}}");
});

it("the block itself, opened before the check has answered, shows the text that was kept", async () => {
  const root = await open();
  let answer!: () => void;
  answers = new Promise<void>((resolve) => { answer = resolve; });
  type("#ab");
  startEditing("query");
  await vi.waitFor(() => expect(editorIn(root).value()).toBe(MACRO));
  answer();
  await written();
  expect(now()).toBe("{{tine-query #ab}}");
  await vi.waitFor(() => expect(editorIn(root).value()).toBe("{{tine-query #ab}}"));
  endEdit("blur");
  expect(now()).toBe("{{tine-query #ab}}");
});

it("a window put aside with the box open is not left", async () => {
  await open();
  type("#ab");
  // The focus stays in the box: the window lost it, not the box.
  box().dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: null }));
  await written();
  expect(now()).toBe(MACRO);
});

it("while pages are renamed the box stays open and says why; then it is written", async () => {
  const root = await open();
  type("#ab");
  const thaw = tryFreezeGraphRewrite()!;
  LEAVE["a click beside it or a Tab away"]();
  await written();
  expect(now()).toBe(MACRO);
  expect(box().value).toBe("#ab");
  expect(root.querySelector(".query-print-refused")?.textContent).toContain("still in this box");
  thaw();
  LEAVE.Save();
  await written();
  expect(now()).toBe("{{tine-query #ab}}");
});

it("a text whose query is gone when it is written is offered to be copied", async () => {
  await open();
  type("#ab");
  setRaw("query", "no query");
  await written();
  expect(now()).toBe("no query");
  expect(toasts().some((toast) => toast.copyText === "#ab")).toBe(true);
});

const capsule = (text: string) => `raw_hex('syntax', '${Buffer.from(text).toString("hex")}')`;

it.each(["content = 'x", "#a\n-- and #b\nand  ", "raw_hex('syntax', '2361')"])("%j, which its macro holds in coded form, opens as typed with its error", async (text) => {
  await open(`{{tine-query ${capsule(text)}}}`);
  expect(box().value).toBe(text);
  expect(document.querySelector(".query-text-pane-diagnostic-message")?.textContent).toBeTruthy();
  // One text, so no conditions to change.
  expect(document.querySelector(".qs-sheet")).toBeNull();
});

it("a text without a mistake that no macro can hold is kept and says which sign it is", async () => {
  await open(`${MACRO}\ntine.result-kinds:: pages-and-blocks`);
  const text = "content = 'a}b'";
  vi.mocked(backend().printQuery).mockImplementation(async (query, _view, dialect, preserve) => {
    if (dialect === "tql") return (query.source as { original: string }).original;
    if (!preserve) throw new QueryPrintRefusedError("syntax", { kind: "syntax", message: "refused" });
    return capsule((query.source as { original: string }).original);
  });
  type(text);
  LEAVE["a click beside it or a Tab away"]();
  await written();
  expect(now()).toBe(`{{tine-query ${capsule(text)}}}\ntine.result-kinds:: pages-and-blocks`);
  await vi.waitFor(() => expect(document.querySelector(".query-text-pane-diagnostic-message")?.textContent).toContain("`}` cannot stand in a quoted text"));
  expect(box().value).toBe(text);
});

it("a text without a mistake that its macro holds in coded form runs neither for blocks nor for pages", async () => {
  await open(`{{tine-query ${capsule("content = 'a}b'")}}}\ntine.result-kinds:: pages-and-blocks`);
  const run = vi.mocked(backend().queryRun);
  await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(2));
  expect(run.mock.calls.every(([query]) => query.diagnostics?.some((d) => !d.disabled))).toBe(true);
});

it("a text too long for its macro is not written; the box stays open with it and says why", async () => {
  const root = await open();
  vi.mocked(backend().printQuery).mockImplementation(async (query, _view, dialect) => {
    if (dialect === "tql") return (query.source as { original: string }).original;
    throw new QueryPrintRefusedError("size", { kind: "size", message: "the query source is too large" });
  });
  const long = `#a and\n${"x".repeat(33_000)}`;
  type(long);
  LEAVE["a click beside it or a Tab away"]();
  await written();
  expect(now()).toBe(MACRO);
  expect(box().value).toBe(long);
  expect(root.querySelector(".query-print-refused")?.textContent).toContain("too large");
});

it("several lines without a mistake are written in the one-line spelling of the printer, never in coded form", async () => {
  await open();
  const print = vi.mocked(backend().printQuery).mockImplementation(async (query, _view, dialect, preserve) =>
    dialect === "tql" ? (query.source as { original: string }).original : preserve ? capsule("not this") : "@block and [[a]] and [[b]]");
  type("#a\nand #b");
  LEAVE["a click beside it or a Tab away"]();
  await written();
  expect(now()).toBe("{{tine-query @block and [[a]] and [[b]]}}");
  expect(print.mock.calls.some(([, , , preserve]) => preserve)).toBe(false);
});

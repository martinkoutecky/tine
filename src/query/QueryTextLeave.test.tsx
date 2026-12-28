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
import { bumpGraphEpoch } from "../graphSession";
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
  vi.spyOn(host, "printQuery").mockImplementation(async (query) => (query.source as { original: string }).original);
  // Which macro takes a text, and how, is the core's answer (crates/tine-query/src/refused_tests.rs).
  vi.spyOn(host, "printTypedQuery").mockImplementation(async (query, view) => ["tql_macro", await host.printQuery(query, view, "tql_macro")]);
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
  vi.mocked(backend().printTypedQuery).mockImplementation(async (query) => ["tql_macro", capsule((query.source as { original: string }).original)]);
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

it("several lines without a mistake are written in the one-line spelling of the printer", async () => {
  await open();
  vi.mocked(backend().printQuery).mockImplementation(async (query, _view, dialect) =>
    dialect === "tql" ? (query.source as { original: string }).original : "@block and [[a]] and [[b]]");
  type("#a\nand #b");
  LEAVE["a click beside it or a Tab away"]();
  await written();
  expect(now()).toBe("{{tine-query @block and [[a]] and [[b]]}}");
});

const SHOWN = "@block and task = 'TODO'";
const THEIRS = "{{tine-query #theirs}}";
/** Holds back every reading of `text` that is asked for from now on, until the returned function is called. With
 *  `block`, only the block's own readings of it; at most `count`. */
function hold(text: string, block = false, count = Infinity) {
  const parse = vi.mocked(backend().parseQuery), read = parse.getMockImplementation()!;
  let release!: () => void;
  const held = new Promise<void>((resolve) => { release = resolve; });
  parse.mockImplementation(async (source, ...rest) => { if (source === text && (!block || rest[0] === "macro_tql") && count-- > 0) await held; return read(source, ...rest); });
  return release;
}
const settle = async () => { for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0)); };
/** Prints a query with its options, as the core does. */
const printOptions = () => vi.mocked(backend().printQuery).mockImplementation(async (query, _view, dialect) => {
  const { original, og_options } = query.source as { original: string; og_options?: string };
  return dialect === "tql" || !og_options ? original : `${original} ${og_options}`;
});

it.each([
  ["and the query then changes", () => { type("#x"); type(SHOWN); setRaw("query", THEIRS); }],
  ["after the query changed", () => { type("#x"); setRaw("query", THEIRS); type(SHOWN); }],
  ["and left before the query changes", () => { type("#x"); type(SHOWN); LEAVE["a click beside it or a Tab away"](); setRaw("query", THEIRS); }],
])("a text changed back to what the box showed, %s, is no change: the box shows the query and writes nothing", async (_when, act) => {
  await open();
  act();
  await vi.waitFor(() => expect(box().value).toBe("#theirs"));
  LEAVE["a click beside it or a Tab away"]();
  dispose();
  await written();
  expect(now()).toBe(THEIRS);
});

it("a text changed back while it is being saved is saved back", async () => {
  await open();
  const release = hold("#ab");
  type("#ab");
  LEAVE.Save();
  type(SHOWN);
  LEAVE.Save();
  release();
  await written();
  expect(now()).toBe(MACRO);
});

it("Tine put aside does not leave the box; Escape still discards", async () => {
  await open();
  type("#half and");
  endEdit("background");
  await written();
  expect(now()).toBe(MACRO);
  expect(box().value).toBe("#half and");
  box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  await written();
  expect(now()).toBe(MACRO);
});

it("a title and a property that another pane changed stand, before the box is left and while its text is read", async () => {
  await open(`{{tine-query ${SHOWN} {:title "Old"}}}\ntine.sort:: a asc`);
  printOptions();
  const release = hold("#mine");
  type("#mine");
  setRaw("query", `{{tine-query ${SHOWN} {:title "New"}}}\ntine.sort:: a asc`);
  LEAVE.Save();
  await settle();
  setRaw("query", `{{tine-query ${SHOWN} {:title "Newer"}}}`);
  release();
  await written();
  expect(now()).toBe('{{tine-query #mine {:title "Newer"}}}');
});

describe("the text goes to the query it was typed for", () => {
  const OTHER = "{{tine-query #other}}";
  const leaveThen = async (before: string, after: string) => {
    await open(before);
    const release = hold("#mine");
    type("#mine");
    LEAVE.Save();
    await settle();
    setRaw("query", after);
    release();
    await written();
  };
  it.each([
    ["one is put before it", `${MACRO} x`, `${OTHER} ${MACRO} x`, `${OTHER} {{tine-query #mine}} x`],
    ["the one after it goes", `${MACRO} ${OTHER}`, `${MACRO} `, "{{tine-query #mine}} "],
    ["it is changed itself", `${MACRO} ${OTHER}`, `${THEIRS} ${OTHER}`, `{{tine-query #mine}} ${OTHER}`],
  ])("when %s", async (_what, before, after, result) => {
    await leaveThen(before, after);
    expect(now()).toBe(result);
  });
  it.each([
    ["another", `${MACRO} ${OTHER}`, OTHER],
    ["an equal one", `one ${MACRO} two ${MACRO}`, `one  two ${MACRO}`],
  ])("and never to %s when it is gone; it is offered to be copied", async (_which, before, after) => {
    await leaveThen(before, after);
    dispose();
    await written();
    expect(now()).toBe(after);
    expect(toasts().some((toast) => toast.copyText === "#mine")).toBe(true);
  });
});

it.each(["#second", "#second and"])("of two saves the later text stands, %j, however long the first is read", async (second) => {
  await open();
  const release = hold("#first");
  type("#first");
  LEAVE.Save();
  type(second);
  LEAVE.Save();
  await settle();
  release();
  await written();
  expect(now()).toBe(`{{tine-query ${second}}}`);
  await vi.waitFor(() => expect(box().value).toBe(second));
  undo();
  expect(now()).toBe("{{tine-query #first}}");
});

it("a text whose save is refused late is still in the box, also when the block was read anew meanwhile", async () => {
  const root = await open();
  vi.mocked(backend().printQuery).mockImplementation(async (query, _view, dialect) => {
    if (dialect === "tql") return (query.source as { original: string }).original;
    throw new QueryPrintRefusedError("size", { kind: "size", message: "the query source is too large" });
  });
  const release = hold("#mine and");
  type("#mine and");
  LEAVE.Save();
  setRaw("query", `${MACRO}\ntine.view:: table`);
  await settle();
  release();
  await written();
  expect(root.querySelector(".query-print-refused")?.textContent).toContain("too large");
  expect(box().value).toBe("#mine and");
  expect(document.querySelector<HTMLButtonElement>(".query-text-pane-save")!.disabled).toBe(false);
});

it("a repaint of the graph while the text is read does not lose the save", async () => {
  await open();
  const release = hold("#mine");
  type("#mine");
  LEAVE.Save();
  bumpGraphEpoch();
  await settle();
  release();
  await written();
  expect(now()).toBe("{{tine-query #mine}}");
});

it("a query that was lost sight of is found by the next save", async () => {
  await open(`${MACRO} x`);
  type("#mine");
  setRaw("query", `${THEIRS} {{tine-query #other}} x`);
  LEAVE.Save();
  await written();
  expect(now()).toBe(`${THEIRS} {{tine-query #other}} x`);
  expect(box().value).toBe("#mine");
  setRaw("query", `${MACRO} x`);
  LEAVE.Save();
  await written();
  expect(now()).toBe("{{tine-query #mine}} x");
});

it("a text typed in a Logseq query is written in the macro and the form that the core names", async () => {
  await open("{{query (task TODO)}}");
  const text = "content like '%a}b%'", typed = vi.mocked(backend().printTypedQuery);
  typed.mockImplementation(async (query) => ["tql_macro", capsule((query.source as { original: string }).original)]);
  type(text);
  LEAVE["a click beside it or a Tab away"]();
  await written();
  expect(typed.mock.calls.map((call) => call[2])).toEqual(["og"]);
  expect(now()).toBe(`{{tine-query ${capsule(text)}}}`);
  await vi.waitFor(() => expect(box().value).toBe(text));
});

describe("until the saved query is read from the block", () => {
  it("the box keeps the saved text and the caret, and typing goes on from it", async () => {
    await open();
    const release = hold("#ab", true);
    type("#ab");
    box().setSelectionRange(1, 1);
    LEAVE.Save();
    await written();
    await settle();
    expect(now()).toBe("{{tine-query #ab}}");
    expect([box().value, box().selectionStart]).toEqual(["#ab", 1]);
    type(`${box().value}c`);
    release();
    await settle();
    LEAVE.Save();
    await written();
    expect(now()).toBe("{{tine-query #abc}}");
  });

  it("a reading of an older state of the block does not bring that state back", async () => {
    await open();
    // The save reads the block for itself, and is answered.
    const older = hold("#theirs", true, 1), newer = hold("#ab", true);
    type("#ab");
    setRaw("query", THEIRS);
    await settle();
    LEAVE.Save();
    await written();
    older();
    await settle();
    expect(now()).toBe("{{tine-query #ab}}");
    expect(box().value).toBe("#ab");
    newer();
    await settle();
    setRaw("query", THEIRS);
    await vi.waitFor(() => expect(box().value).toBe("#theirs"));
  });
});

it("a text changed back, whose query was replaced meanwhile, leaves no error of its own behind", async () => {
  const broken = "stat = 'x' and #b";
  await open(`{{tine-query ${broken}}}`);
  type("#x");
  setRaw("query", THEIRS);
  await settle();
  type(broken);
  await vi.waitFor(() => expect(box().value).toBe("#theirs"));
  await new Promise((resolve) => setTimeout(resolve, 250));
  expect(document.querySelector(".query-text-pane-error, .query-text-pane-diagnostic")).toBeNull();
  expect(box().getAttribute("aria-invalid")).toBeNull();
  expect(document.querySelector(".query-stale")).toBeNull();
});

// What is typed under "Edit as text", in the block it stands in: it belongs to one query, and the rows, the
// preview and the box show one query between them. A small engine reads `@block and content = 'a' and ...`.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal, For, type JSX } from "solid-js";
import { backend } from "../interface/backend";
import { installDiskHost } from "../diskHost.test.support";
import { bindTestHost } from "../document/host/wiring.test.support";
import { loadSingle, resetStore } from "../document/workingSet";
import { isConflicted, loadedPage, node, setRaw, undo } from "../document";
import { endEdit } from "../document/editorController";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { setGraphMeta } from "../graphSession";
import { flushKeptTexts, loadKeptTexts, resetKeptTextsForTests, waitingTexts } from "../keptText";
import { announceKeptTexts } from "../keptPlace";
import { resetQueryTextOpenForTests } from "../prefs/navSettings";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { setToasts, toasts } from "../toasts";
import { QueryBuilder, type BuilderSession, type QueryWriter } from "./QueryBuilderView";
import { QueryWorkspace } from "./QueryWorkspace";
import { ShareDialog } from "../references/view/ShareDialog";
import { closeShareDialog, openShareDialog, shareTarget } from "../shareState";
import type { PaneRouter } from "../navigation/router";
import type { Filter, Query } from "./queryIr";
import type { BlockDto, GraphMeta, PageRead, QueryPublicationRequest } from "../types";

const said = (...words: string[]) => `@block and ${words.map((word) => `content = '${word}'`).join(" and ")}`;
const macro = (...words: string[]) => `{{tine-query ${said(...words)}}}`;
const leaf = (text: string): Filter => ({ kind: "leaf", leaf: { kind: "attr", attr: "content", op: "eq", value: { kind: "text", text } } });
const wordsOf = (filter: Filter): string[] => filter.kind === "and" ? filter.items.flatMap(wordsOf)
  : filter.kind === "leaf" && filter.leaf.kind === "attr" && filter.leaf.value.kind === "text" ? [filter.leaf.value.text] : [];
const read = (text: string): Query => {
  const words = [...text.matchAll(/content = '(\w+)'/g)].map((found) => found[1]);
  if (/content = ('\w*)?$/.test(text)) throw new Error("half a condition");
  return { anchor: "block", filter: { kind: "and", items: words.map(leaf) }, diagnostics: [], source: { kind: "tql", original: text, og_options: "" } };
};

let file: PageRead, starts = 0, dispose: (() => void) | undefined;
const id = (name: string) => `${name}-${starts}`;
const block = (name: string, raw: string): BlockDto => ({ id: id(name), raw, children: [], collapsed: false } as unknown as BlockDto);
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
/** Longer than the pause after which typed text is read. */
const READ_MS = 260;

async function start(...raws: string[]): Promise<void> {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
  vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (text) => ({ query: read(text), view: {} }));
  vi.spyOn(backend(), "printQuery").mockImplementation(async (query) => said(...wordsOf(query.filter)));
  file = { id: "pages/P.md", rev: "r0", name: "P", title: "P", kind: "page", format: "md", pre_block: null, blocks: raws.map((raw, at) => block(`b${at}`, raw)) } as unknown as PageRead;
  vi.spyOn(backend(), "getPage").mockImplementation(async () => structuredClone(file));
  const host = await bindTestHost();
  loadSingle(structuredClone(file));
  let writes = 0;
  installDiskHost(host, { read: () => structuredClone(file), write: (_name, dto) => {
    file = { ...structuredClone(dto), id: file.id, rev: `w${++writes}` } as PageRead;
    return file.rev!;
  } });
  setGraphMeta({ key: "g", root: "/g" } as unknown as GraphMeta);
  await loadKeptTexts();
  const root = document.createElement("main");
  document.body.append(root);
  dispose = render(() => <For each={loadedPage("P")?.roots}>{(root) => <Block id={root} />}</For>, root);
}
/** Nothing of this start runs any more. */
function killed(): void {
  dispose?.(); dispose = undefined;
  clearTransientLayersForTest(); resetKeptTextsForTests(); resetSharedQueryResultsForTests(); resetStore();
  document.body.replaceChildren(); starts++;
}
const box = (at = 0) => document.querySelectorAll<HTMLTextAreaElement>(".query-text-pane-input")[at];
const type = (text: string, at = 0) => { box(at).focus(); box(at).value = text; box(at).dispatchEvent(new Event("input", { bubbles: true })); };
const rows = () => [...document.querySelectorAll(".qs-row .qs-value")].map((value) => value.textContent!.trim());
const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>("button")].filter((one) => one.textContent!.trim() === label);
const notice = () => document.querySelector(".kept-draft-notice")?.textContent ?? "";
const showSaved = () => document.querySelector<HTMLButtonElement>(".kept-draft-saved")!.click();
const save = () => document.querySelector<HTMLButtonElement>(".query-text-pane-save")!;
const removeRow = (at: number) => document.querySelectorAll<HTMLButtonElement>(".qs-row-remove")[at].click();
/** Choose `action` in the menu of the query `at`: "Edit" shows the conditions, "Edit as text" the text. */
async function choose(action: string, at = 0): Promise<void> {
  const menu = await vi.waitFor(() => { const found = document.querySelectorAll<HTMLElement>(".qc-actions > summary")[at]; expect(found).toBeTruthy(); return found; });
  if (!menu.closest("details")!.open) menu.click();
  const item = await vi.waitFor(() => { const found = button(action); expect(found.length).toBeGreaterThan(0); return found.at(-1)!; });
  item.click();
  await wait(20);
}
const asText = async (at = 0) => {
  await choose("Edit as text", at);
  await vi.waitFor(() => expect(box()?.value).toBeTruthy());
};
const files = async () => (await backend().keptTexts("g")).texts.map(({ text }) => text).sort();

const values = () => [...document.querySelectorAll<HTMLTextAreaElement>(".query-text-pane-input")].map((one) => one.value);
const saves = () => [...document.querySelectorAll<HTMLButtonElement>(".query-text-pane-save")];
const texts = () => waitingTexts().map(({ text }) => text).sort();
/** Another window keeps `text` for the query `on` that stands alone in its block. */
const theirs = (text: string, on: string, at = Date.now() + 5000) => backend().keepText("g", { id: `${at}.json`, rev: "theirs", at, text,
  place: { kind: "query", saved: on, at: { on: "block", page: "P", kind: "page", raw: on } } }, []);

beforeAll(initParser);
beforeEach(() => resetQueryTextOpenForTests(false));
afterEach(async () => {
  endEdit("page-navigation");
  killed();
  vi.restoreAllMocks();
  for (const { id: name, rev } of (await backend().keptTexts("g")).texts) await backend().dropKeptText("g", name, [rev]);
  setToasts([]); setGraphMeta(null);
});

it("one of two queries in a block: the other never shows what was typed for it, also after a restart", async () => {
  const raw = `${macro("one")} and ${macro("two")}`;
  await start(raw);
  await asText(0);
  type(said("one", "more"));
  await wait(READ_MS);
  document.querySelector<HTMLElement>(".query-text-pane-input")!.blur();
  await flushKeptTexts();
  await asText(1);
  const shown = () => [...document.querySelectorAll<HTMLTextAreaElement>(".query-text-pane-input")].map((one) => one.value);
  await vi.waitFor(() => expect(shown().at(-1)).toBe(said("two")));
  killed();
  await start(raw);
  await asText(1);
  await vi.waitFor(() => expect(shown()).toEqual([said("two")]));
  killed();
  await start(raw);
  await asText(0);
  await vi.waitFor(() => expect(shown()).toEqual([said("one", "more")]));
  await wait(READ_MS);
  save().click();
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(`${macro("one", "more")} and ${macro("two")}`));
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
});

it("a block with the same query twice: after a restart the text is in Unsaved work and in neither", async () => {
  await start(`${macro("one")} and ${macro("one")}`);
  await asText(0);
  type(said("one", "more"));
  await flushKeptTexts();
  killed();
  await start(`${macro("one")} and ${macro("one")}`);
  for (const at of [0, 1]) {
    await asText(at);
    expect(box().value).toBe(said("one"));
    killed();
    await start(`${macro("one")} and ${macro("one")}`);
  }
  expect(waitingTexts().map(({ text }) => text)).toEqual([said("one", "more")]);
});

it("the rows show the text that is typed, and changing them saves that one query and ends the text", async () => {
  await start(macro("one", "two"));
  await asText();
  type(said("one", "two", "three"));
  await wait(READ_MS);
  await choose("Edit");
  await vi.waitFor(() => expect(rows()).toEqual(["one", "two", "three"]));
  expect(notice(), "that these rows are not saved is said over them").not.toBe("");
  removeRow(0);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("two", "three")));
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
  await asText();
  expect(box().value).toBe(said("two", "three"));
  expect(waitingTexts()).toEqual([]);
});

it("thrown away for the saved version: the rows show the saved query at once, and a row edit builds on that", async () => {
  await start(macro("one", "two"));
  await asText();
  type(said("three"));
  await flushKeptTexts();
  killed();
  await start(macro("one", "two"));
  await choose("Edit");
  await wait(READ_MS);
  await vi.waitFor(() => expect(rows()).toEqual(["three"]));
  showSaved();
  expect(rows()).toEqual(["one", "two"]);
  removeRow(0);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("two")));
});

it("a query changed while its text box is open: the box keeps the text and says so, the rows show the saved query", async () => {
  await start(macro("one"));
  await asText();
  type(said("one", "mine"));
  await wait(READ_MS);
  setRaw(id("b0"), macro("theirs", "more"));
  await vi.waitFor(() => expect(notice()).toContain("changed"));
  expect(box().value).toBe(said("one", "mine"));
  await choose("Edit");
  await vi.waitFor(() => expect(rows()).toEqual(["theirs", "more"]));
  removeRow(1);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("theirs")));
  expect(waitingTexts().map(({ text }) => text), "what was typed is still there").toEqual([said("one", "mine")]);
  await flushKeptTexts();
  killed();
  await start(macro("theirs"));
  await asText();
  expect(box().value, "it was typed on another query").toBe(said("theirs"));
  await announceKeptTexts();
  expect(waitingTexts()).toHaveLength(1);
});

it("a text that is no query leaves the saved one in force", async () => {
  await start(macro("one"));
  await asText();
  type("@block and content = 'on");
  await wait(READ_MS);
  await choose("Edit");
  expect(rows()).toEqual(["one"]);
  removeRow(0);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro()));
  expect(waitingTexts().map(({ text }) => text)).toEqual(["@block and content = 'on"]);
});

/** A dialog's builder: no block, always open, and its query is the text it holds. */
function dialog(source: string) {
  const [text, setText] = createSignal(source);
  const [now, setNow] = createSignal<BuilderSession>({ query: read(source), view: {} });
  const root = document.createElement("div");
  document.body.append(root);
  resetQueryTextOpenForTests(true);
  let writer!: QueryWriter;
  const end = render(() => <QueryBuilder session={now} source={text} writer={(write) => { writer = write; }} sheetAlwaysOpen paneDialect="tql" onChange={async (next) => {
    const to = said(...wordsOf(next.query.filter));
    writer(to, () => { setNow(next); setText(to); }, next);
    return true;
  }} />, root);
  return { text, end };
}

it("in a dialog: Save ends the text, for good", async () => {
  await start("nothing");
  const { text, end } = dialog(said("one"));
  await vi.waitFor(() => expect(box().value).toBe(said("one")));
  type(said("one", "two"));
  await wait(READ_MS);
  save().click();
  await vi.waitFor(() => expect(text()).toBe(said("one", "two")));
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  expect(waitingTexts()).toEqual([]);
  end();
});

it("typed before the query was printed, it stays in its box and is found there after a restart", async () => {
  await start("nothing");
  let printed!: () => void;
  vi.spyOn(backend(), "printQuery").mockImplementation((query) => new Promise((done) => { printed = () => done(said(...wordsOf(query.filter))); }));
  const { end } = dialog(said("one"));
  await vi.waitFor(() => expect(box()).toBeTruthy());
  type("early");
  await wait(20);
  printed();
  await wait(20);
  expect(box().value).toBe("early");
  await flushKeptTexts();
  end();
  killed();
  await start("nothing");
  const again = dialog(said("one"));
  await vi.waitFor(() => expect(box().value).toBe("early"));
  again.end();
  const other = dialog(said("other"));
  await vi.waitFor(() => expect(box().value).toBe(said("other")));
  other.end();
  expect(toasts()).toEqual([]);
});

/** The two dialogs with a builder, on the query `one`. */
const DIALOGS: Record<string, { draw(): JSX.Element; close(): void }> = {
  "the query workspace": {
    draw: () => {
      const route = { kind: "query" as const, id: "dialog", sourceKind: "dsl" as const, source: macro("one"), presentation: "list" as const };
      return <QueryWorkspace route={route} router={{ route: () => route, updateActiveQuery: vi.fn(), replaceActiveRoute: vi.fn(), openPage: vi.fn(), openInNewTab: vi.fn(), openPageTarget: vi.fn(), openPageAtBlock: vi.fn() } as unknown as PaneRouter} />;
    },
    close: () => document.querySelector<HTMLButtonElement>(".query-advanced-header button")!.click(),
  },
  "the share dialog": {
    draw: () => {
      openShareDialog({ macro: macro("one"), query: { argument: said("one"), dialect: "macro_tql", properties: [], currentPage: "P", hostBlockId: null, name: "Q" } as unknown as QueryPublicationRequest });
      return <ShareDialog target={shareTarget} />;
    },
    close: closeShareDialog,
  },
};
it.each(Object.keys(DIALOGS).flatMap((which) => ["it is closed", "a newer edit comes, and that is refused"].map((how) => [which, how])))("%s: Save, and before the query is printed %s: the text stays kept", async (which, how) => {
  await start("nothing");
  resetQueryTextOpenForTests(true);
  const root = document.createElement("div");
  document.body.append(root);
  const { draw, close } = DIALOGS[which];
  const end = render(draw, root);
  await wait(20);
  root.querySelector<HTMLButtonElement>(".query-advanced-toggle")?.click();
  await vi.waitFor(() => expect(box()?.value).toBeTruthy());
  type(said("one", "more"));
  await wait(READ_MS);
  const prints: { done(): void; refuse(): void }[] = [];
  vi.spyOn(backend(), "printQuery").mockImplementation((query) => new Promise((done, fail) => {
    prints.push({ done: () => done(said(...wordsOf(query.filter))), refuse: () => fail(new Error("no")) });
  }));
  const shown = prints.length;
  save().click();
  await vi.waitFor(() => expect(prints.length).toBeGreaterThan(shown));
  const first = prints.length;
  if (how === "it is closed") close();
  else {
    removeRow(0);
    await vi.waitFor(() => expect(prints.length).toBeGreaterThan(first));
    for (const print of prints.slice(first)) print.refuse();
    await wait(20);
  }
  for (const print of prints.slice(0, first)) print.done();
  await wait(50);
  await flushKeptTexts();
  expect(await files()).toEqual([said("one", "more")]);
  end(); closeShareDialog();
});

it("a save that lands late takes nothing that was typed after it", async () => {
  await start(macro("one"));
  await asText();
  type(said("two"));
  await wait(READ_MS);
  let print!: () => void;
  vi.spyOn(backend(), "printQuery").mockImplementationOnce((query) => new Promise((done) => { print = () => done(said(...wordsOf(query.filter))); }));
  save().click();
  await vi.waitFor(() => expect(print).toBeTruthy());
  type(said("two", "newer"));
  print();
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("two")));
  await wait(50);
  expect(waitingTexts().map(({ text }) => text)).toEqual([said("two", "newer")]);
  expect(box().value).toBe(said("two", "newer"));
});

const [ONE, TWO, THREE] = ["one", "two", "three"].map((word) => macro(word));
it.each([
  ["another query is put before it", ONE, `${macro("new")} and ${ONE}`],
  ["the two change places", `${ONE} and ${TWO}`, `${TWO} and ${ONE}`],
  ["it is removed", `${ONE} and ${TWO} and ${THREE}`, `${TWO} and ${THREE}`],
])("%s while its text box is open: Save never writes the text over the query that stands there now", async (_how, before, after) => {
  await start(before);
  await asText(0);
  type(said("one", "more"));
  await wait(READ_MS);
  expect(saves()[0].disabled).toBe(false);
  setRaw(id("b0"), after);
  await wait(READ_MS + 100);
  expect(saves().some((button) => !button.disabled)).toBe(false);
  saves()[0]?.click();
  await wait(100);
  expect(node(id("b0")).raw).toBe(after);
  expect(texts()).toEqual([said("one", "more")]);
});

it("words written beside a query that stands alone show; its text is in its box, and after a restart it is there when a key was typed since", async () => {
  await start(ONE);
  await asText();
  type(said("one", "more"));
  await wait(READ_MS);
  setRaw(id("b0"), `${ONE} and words`);
  await wait(50);
  expect(document.querySelector("main")!.textContent).toContain("and words");
  await asText();
  expect(values()).toEqual([said("one", "more")]);
  type(said("one", "more", "still"));
  await flushKeptTexts();
  killed();
  await start(`${ONE} and words`);
  await asText();
  expect(values()).toEqual([said("one", "more", "still")]);
});

it("the sheet stays open and only its field was left: a text of another window does not come in, and a row edit changes the saved query", async () => {
  await start(macro("one", "two"));
  await asText();
  box().focus(); box().blur();
  await theirs(said("theirs"), macro("one", "two"));
  await loadKeptTexts();
  await wait(READ_MS);
  expect(values()).toEqual([said("one", "two")]);
  await choose("Edit");
  expect(rows()).toEqual(["one", "two"]);
  removeRow(0);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(TWO));
  expect(texts()).toEqual([said("theirs")]);
});

it("thrown away on the rows, the text tab of the same sheet shows the saved query, not an older text", async () => {
  await start(ONE);
  await theirs(said("older"), ONE, 1);
  await theirs(said("newer"), ONE, 2);
  await loadKeptTexts();
  await choose("Edit");
  await vi.waitFor(() => expect(rows()).toEqual(["newer"]));
  showSaved();
  await vi.waitFor(() => expect(rows()).toEqual(["one"]));
  await choose("Edit as text");
  await wait(50);
  expect(values()).toEqual([said("one")]);
  expect(texts()).toEqual([said("older")]);
});

it.each([true, false])("of two identical queries the one typed on is changed by hand: the other never gets the text (restart: %s)", async (again) => {
  await start(`${macro("one")} and ${macro("one")}`);
  await asText(0);
  type(said("one", "more"));
  await wait(READ_MS);
  box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  await vi.waitFor(() => expect(box()).toBeUndefined());
  const raw = `${macro("two")} and ${macro("one")}`;
  setRaw(id("b0"), raw);
  await wait(READ_MS + 100);
  await flushKeptTexts();
  if (again) { killed(); await start(raw); }
  await asText(1);
  await wait(50);
  expect(values()).toEqual([said("one")]);
});

const rename = async (to: string, at = 0) => {
  const title = document.querySelectorAll<HTMLElement>(".query-title")[at];
  title.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  title.click();
  const field = await vi.waitFor(() => { const found = document.querySelector<HTMLInputElement>("input.query-title-input"); expect(found).toBeTruthy(); return found!; });
  field.value = to;
  field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
};

it("Undo of the row edit that a text was sent with, before the page is saved: the text waits again on its query", async () => {
  await start(macro("one", "two"));
  await asText();
  type(said("one", "two", "three"));
  await wait(READ_MS);
  await flushKeptTexts();
  file = { ...file, rev: "outside" } as PageRead;
  await choose("Edit");
  await vi.waitFor(() => expect(rows()).toEqual(["one", "two", "three"]));
  removeRow(0);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("two", "three")));
  await vi.waitFor(() => expect(isConflicted("P")).toBe(true), { timeout: 3000 });
  expect(texts()).toEqual([]);
  undo();
  await vi.waitFor(() => expect(texts()).toEqual([said("one", "two", "three")]), { timeout: 3000 });
  await flushKeptTexts();
  expect(await files()).toEqual([said("one", "two", "three")]);
  await asText();
  await vi.waitFor(() => expect(values()).toEqual([said("one", "two", "three")]));
  expect(notice()).not.toContain("changed");
});

it("a row edit while the text is half a condition: the text can be finished and saved", async () => {
  await start(macro("one", "two"));
  await asText();
  type("@block and content = 'on");
  await wait(READ_MS);
  await choose("Edit");
  removeRow(0);
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("two")));
  await choose("Edit as text");
  expect(notice()).not.toContain("changed");
  expect(values()).toEqual(["@block and content = 'on"]);
  type(said("three"));
  await wait(READ_MS);
  expect(notice()).not.toContain("changed");
  save().click();
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("three")));
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
});

it("the query gets a title while a text waits on it, also with its box shut: the text goes along and can be saved", async () => {
  await start(macro("one"));
  titled();
  await asText();
  type(said("one", "more"));
  await wait(READ_MS);
  box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  await flushKeptTexts();
  await rename("Named");
  await vi.waitFor(() => expect(node(id("b0")).raw).toContain("Named"));
  await wait(READ_MS);
  await asText();
  expect(values()).toEqual([said("one", "more")]);
  expect(notice()).not.toContain("changed");
  await vi.waitFor(() => expect(save().disabled).toBe(false));
  undo();
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(ONE));
  await vi.waitFor(() => expect(notice(), "Undo is no change that the builder made").toContain("changed"));
});

it("a sort that is written in the query is changed while a text waits on it: the text can still be saved", async () => {
  await start(ONE);
  vi.mocked(backend().printQuery).mockImplementation(async (query, view) => `${said(...wordsOf(query.filter))}${view.sample ? ` sample ${view.sample}` : ""}`);
  await asText();
  type(said("one", "more"));
  await wait(READ_MS);
  await choose("View");
  const sample = await vi.waitFor(() => { const found = document.querySelector<HTMLInputElement>("input[inputmode=numeric]"); expect(found).toBeTruthy(); return found!; });
  sample.value = "5";
  sample.dispatchEvent(new Event("input", { bubbles: true }));
  sample.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  await vi.waitFor(() => expect(node(id("b0")).raw).toContain("sample 5"));
  await choose("Edit as text");
  await wait(READ_MS);
  expect(notice()).not.toContain("changed");
  expect(values()).toEqual([said("one", "more")]);
  expect(save().disabled).toBe(false);
});

const titled = () => vi.mocked(backend().printQuery).mockImplementation(async (query) => {
  const title = (query.source as { og_options?: string }).og_options ?? "";
  return `${said(...wordsOf(query.filter))}${title ? ` ${title}` : ""}`;
});
const shut = async () => { box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); await vi.waitFor(() => expect(box()).toBeUndefined()); };

it.each([ONE, `${ONE}\nid:: 6507cd0f-0000-4000-8000-000000000001`])("the query gets a title while a text waits on it, and Tine starts again: the text is in its box (%s)", async (raw) => {
  await start(raw);
  titled();
  await asText();
  type(said("one", "more"));
  await wait(READ_MS);
  await shut();
  await flushKeptTexts();
  await rename("Named");
  await vi.waitFor(() => expect(node(id("b0")).raw).toContain("Named"));
  await flushKeptTexts();
  const after = node(id("b0")).raw;
  killed();
  await start(after);
  titled();
  await asText();
  await wait(50);
  expect({ shown: values(), texts: texts() }).toEqual({ shown: [said("one", "more")], texts: [said("one", "more")] });
});

it("two queries are the same for a moment, then Tine changes the one a text waits on: the other does not get it", async () => {
  const raw = `${ONE} and ${TWO}`;
  await start(raw);
  await asText(1);
  type(said("two", "more"));
  await wait(READ_MS);
  await shut();
  await flushKeptTexts();
  killed();
  await start(raw);
  titled();
  await wait(50);
  setRaw(id("b0"), `${TWO} and ${TWO}`);
  await wait(READ_MS);
  await rename("Named", 1);
  await vi.waitFor(() => expect(node(id("b0")).raw).toMatch(/^[^N]*and .*Named/));
  await wait(READ_MS);
  await asText(0);
  await wait(50);
  expect(node(id("b0")).raw.startsWith(TWO)).toBe(true);
  expect(values()).toEqual([said("two")]);
});

it("Save, and the user leaves the page before the query is printed: the query is written and its text ends", async () => {
  await start(ONE);
  await asText();
  type(said("one", "more"));
  await wait(READ_MS);
  await flushKeptTexts();
  let print!: () => void;
  vi.spyOn(backend(), "printQuery").mockImplementation((query) => new Promise((done) => { print = () => done(said(...wordsOf(query.filter))); }));
  save().click();
  await vi.waitFor(() => expect(print).toBeTruthy());
  dispose?.(); dispose = undefined;
  print();
  await vi.waitFor(() => expect(node(id("b0")).raw).toBe(macro("one", "more")));
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
});

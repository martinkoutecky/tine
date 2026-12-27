// What is typed into a box that waits for its button, from the box itself: a reply, a formula, a query as
// text. Tine is killed (nothing runs any more, only the files are left), the box is closed in each way, the
// page changes, the text is sent. Custom CSS: components/CssEditor.test.tsx; Quick Capture:
// capture.typedText.test.tsx; the real files and a real kill: src-tauri/src/kept_text_tests.rs.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal, For, Show, type JSX } from "solid-js";
import { safeClose } from "./App";
import { backend } from "./interface/backend";
import { installDiskHost } from "./diskHost.test.support";
import { bindTestHost } from "./document/host/wiring.test.support";
import { loadSingle, resetStore } from "./document/workingSet";
import { flushAll } from "./document/host/wiring";
import { endEdit } from "./document/editorController";
import { deleteBlock, insertEmptyChildBlock, isConflicted, loadedPage, node, resolveConflict, setRaw, undo } from "./document";
import { moveBlocksRelative } from "./document/edits/moves";
import { setGraphMeta } from "./graphSession";
import { runGlobalCommand } from "./actions/keybindings";
import { dismissTopTransient } from "./actions/transientLayers";
import { FormulaEditor } from "./sheet/FormulaEditor";
import { closeFormulaEditor, openFormulaEditor } from "./ui";
import { CommentSurface } from "./comments/view/CommentSurface";
import { Block } from "./render/BlockView";
import { initParser, blockRegions } from "./text/parse";
import { setToasts, toasts } from "./toasts";
import { QueryBuilder, type BuilderSession } from "./query/QueryBuilderView";
import { taskFilter } from "./query/queryBuilder";
import { resetQueryTextOpenForTests } from "./prefs/navSettings";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { closeUnsavedRecovery, openUnsavedRecovery } from "./unsavedRecovery";
import { announceKeptTexts } from "./keptPlace";
import { dropText, flushKeptTexts, loadKeptTexts, resetKeptTextsForTests, waitingTexts } from "./keptText";
import type { BlockDto, GraphMeta, PageRead, RefGroup } from "./types";

const THREAD = "Needle one\ntine.quote:: first";
let starts = 0, file: PageRead, second: PageRead | undefined, dispose: (() => void) | undefined;
/** Block ids are new in each start, as they are in Tine. */
const id = (name: string) => `${name}-${starts}`;
const block = (name: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id: id(name), raw, children, collapsed: false,
  properties: blockRegions(raw, "md").properties.filter((p) => p.primary).map((p) => [p.key, p.value]) } as BlockDto);
const page = (): BlockDto[] => [
  block("p", "first then last", [block("thread", THREAD), block("other", "Needle two\ntine.quote:: last")]),
  block("table", "Table\ntine.view:: table\ntine.formula.sum:: owner", [block("row", "Row one\nowner:: old")]),
  block("query", "{{query (task TODO)}}"),
];
const $ = <E extends HTMLElement>(selector: string) => document.querySelector<E>(selector);
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const type = (selector: string, text: string) => {
  const box = $<HTMLTextAreaElement>(selector)!;
  box.focus(); box.value = text;
  box.dispatchEvent(new Event("input", { bubbles: true }));
};
const files = async () => (await backend().keptTexts("g")).texts.map(({ text }) => text).sort();

async function start(blocks = page(), name = "P"): Promise<void> {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  vi.spyOn(backend(), "queryFacets").mockResolvedValue([]);
  vi.spyOn(backend(), "printQuery").mockResolvedValue("@block and task is TODO");
  file = { id: `pages/${name}.md`, rev: "r0", name, title: name, kind: "page", format: "md", pre_block: null, blocks } as unknown as PageRead;
  vi.spyOn(backend(), "getPage").mockImplementation(async (asked) => asked === name ? structuredClone(file) : null);
  let writes = 0;
  const host = await bindTestHost();
  loadSingle(structuredClone(file));
  installDiskHost(host, { read: (key) => structuredClone(key === second?.id ? second : file), write: (key, dto) => {
    if (key === second?.id) return (second = { ...structuredClone(dto), id: key, rev: `w${++writes}` } as PageRead).rev!;
    file = { ...structuredClone(dto), id: file.id, rev: `w${++writes}` } as PageRead;
    return file.rev!;
  } });
  setGraphMeta({ key: "g", root: "/g" } as unknown as GraphMeta);
  await loadKeptTexts();
}
/** Nothing of this start runs any more. */
function killed(): void {
  dispose?.(); dispose = undefined;
  closeFormulaEditor(); resetKeptTextsForTests(); resetStore();
  document.body.innerHTML = ""; starts++;
}
function draw(view: () => JSX.Element): void {
  dispose?.();
  const root = document.createElement("main");
  root.className = "main-content"; root.dataset.paneId = "main";
  document.body.append(root);
  Object.defineProperty(root, "clientWidth", { value: 1400 });
  dispose = render(view, root);
}

interface Box { name: string; open(): Promise<void>; field: string; text: string; cancel: string; shown?: string; beside?: string }
const thread = (which: string) => `textarea.comment-reply-draft[data-reply-root="${id(which)}"]`;
const formula = (mode: "add" | "edit") => async () => {
  closeFormulaEditor();
  draw(() => <FormulaEditor />);
  openFormulaEditor({ mode, ownerId: id("table"), x: 10, y: 10, expr: mode === "edit" ? "owner" : "", formulas: [["sum", "owner"]], fields: [],
    ...(mode === "edit" ? { name: "sum", home: { kind: "block", id: id("table") } } : {}) });
  await wait(20);
  if (!$("textarea.formula-editor-textarea")) $(".formula-editor-raw-toggle")!.click();
};
const comments = async () => {
  draw(() => <CommentSurface main page={loadedPage("P")}><For each={loadedPage("P")?.roots}>{(root) => <Block id={root} />}</For></CommentSurface>);
  await vi.waitFor(() => expect($(thread("thread"))).not.toBeNull());
};
const query = async (inline = false) => {
  resetQueryTextOpenForTests(true);
  const [now, setNow] = createSignal<BuilderSession>({ query: { anchor: "block", filter: taskFilter(["TODO"]), source: { kind: "tql", original: "x" } }, view: {}, warnings: [], dialect: "tql" } as unknown as BuilderSession);
  draw(() => <QueryBuilder session={now} onChange={setNow} blockId={id("query")} inline={inline} openRequest={() => inline ? { n: 1, tab: "text" } : null} />);
  $(".qs-gear")?.click();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(".query-text-pane-input")?.value).toBeTruthy());
};
const BOXES: Box[] = [
  { name: "a reply", open: comments, get field() { return thread("thread"); }, text: "a reply\nof two lines", cancel: ".comment-composer.expanded .comment-composer-footer button" },
  { name: "a new formula", open: formula("add"), field: "textarea.formula-editor-textarea", text: 'owner + "half', cancel: ".formula-editor-btn:not(.primary)", beside: ".formula-editor-overlay" },
  { name: "a formula of a column", open: formula("edit"), field: "textarea.formula-editor-textarea", text: "owner + ", cancel: ".formula-editor-btn:not(.primary)", beside: ".formula-editor-overlay" },
  { name: "a query as text", open: () => query(), field: ".query-text-pane-input", text: "@block and content has", cancel: ".query-text-pane-dismiss" },
];

beforeAll(async () => { await initParser(); HTMLElement.prototype.scrollIntoView = () => {}; });
beforeEach(() => start());
afterEach(async () => {
  safeClose.reset(); closeUnsavedRecovery(); endEdit("page-navigation");
  killed();
  vi.restoreAllMocks();
  for (const { id: file, rev } of (await backend().keptTexts("g")).texts) await backend().dropKeptText("g", file, [rev]);
  setToasts([]); setGraphMeta(null); second = undefined;
});

it.each(BOXES)("$name: killed a second after the last key, it is back in its box and in the list", async (box) => {
  await box.open();
  type(box.field, "x");
  type(box.field, box.text);
  await wait(1050);
  killed();
  await start();
  await box.open();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(box.field)?.value).toBe(box.text));
  openUnsavedRecovery();
  const list = document.createElement("div");
  document.body.append(list);
  const close = render(() => <UnsavedRecovery />, list);
  await vi.waitFor(() => {
    expect(document.querySelectorAll(".kept-text-entry")).toHaveLength(1);
    expect($(".kept-text-entry pre")!.textContent).toBe(box.text);
    expect($(".kept-text-entry h4")!.textContent).toContain("P");
  });
  close();
});

const WAYS: Record<string, (box: Box) => void> = {
  Escape: (box) => { $(box.field)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); dismissTopTransient("escape"); },
  Back: () => { dismissTopTransient("back"); },
  "a click beside it": (box) => {
    const beside = box.beside ? $(box.beside)! : document.body;
    for (const event of ["pointerdown", "mousedown"]) beside.dispatchEvent(new MouseEvent(event, { bubbles: true, button: 0 }));
    $(box.field)?.blur();
    beside.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
  },
  "its page going away": () => { dispose?.(); dispose = undefined; },
  "a close": () => { void safeClose.prepare(); },
};
it.each(BOXES.flatMap((box) => Object.keys(WAYS).map((way) => ({ name: box.name, way, box }))))("$name: $way writes it at that moment and keeps it", async ({ box, way }) => {
  await box.open();
  const confirm = vi.spyOn(backend(), "confirm");
  type(box.field, "x");
  await wait(20);
  type(box.field, box.text);
  WAYS[way](box);
  await vi.waitFor(async () => expect(await files()).toEqual([box.text]), { timeout: 400 });
  expect(confirm).not.toHaveBeenCalled();
  killed();
  await start();
  await box.open();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(box.field)?.value).toBe(box.text));
});

it.each(BOXES)("$name: its Cancel throws it away without a question, for good", async (box) => {
  await (box.name === "a query as text" ? query(true) : box.open());
  const confirm = vi.spyOn(backend(), "confirm");
  type(box.field, box.text);
  await wait(50);
  $(box.cancel)!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 400 });
  expect(confirm).not.toHaveBeenCalled();
  killed();
  await start();
  expect(waitingTexts()).toEqual([]);
});

it.each(BOXES.slice(1))("$name: opened with a draft it says so, and shows the saved version on one click", async (box) => {
  await box.open();
  const saved = $<HTMLTextAreaElement>(box.field)!.value;
  expect($(".kept-draft-notice")).toBeNull();
  type(box.field, box.text);
  expect($(".kept-draft-notice"), "not while it is typed the first time").toBeNull();
  WAYS.Escape(box);
  await flushKeptTexts();
  killed();
  await start();
  await box.open();
  await vi.waitFor(() => expect($(".kept-draft-notice")).not.toBeNull());
  $(".kept-draft-saved")!.click();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(box.field)?.value).toBe(saved));
  await vi.waitFor(async () => expect(await files()).toEqual([]));
});

it("a raw field inside the formula builder counts, also while its text is no expression", async () => {
  const open = async () => {
    closeFormulaEditor();
    draw(() => <FormulaEditor />);
    openFormulaEditor({ mode: "edit", ownerId: id("table"), x: 10, y: 10, name: "sum", expr: "!done && owner", formulas: [], fields: [], home: { kind: "block", id: id("table") } });
    await wait(20);
  };
  await open();
  const field = "input.formula-builder-raw-inline, input.formula-builder-raw-input";
  expect($(field)).not.toBeNull();
  type(field, "!don");
  type(field, "!(don");
  expect($<HTMLInputElement>(field)!.value, "the field keeps what is typed").toBe("!(don");
  await wait(1050);
  killed();
  await start();
  await open();
  const shown = $<HTMLTextAreaElement>("textarea.formula-editor-textarea")!.value;
  expect(shown).toContain("!(don");
  expect(shown, "the rest of the expression is still there").toContain("owner");
});

it("a reply goes back to its own thread when the page around it changed, to the comment as it was at the last key", async () => {
  await comments();
  type(thread("thread"), "m");
  setRaw(id("thread"), "Needle one, edited\ntine.quote:: first");
  await wait(20);
  type(thread("thread"), "mine");
  await flushKeptTexts();
  killed();
  await start([block("new", "a block above"), block("p", "first then last", [block("other", "Needle two\ntine.quote:: last"), block("thread", "Needle one, edited\ntine.quote:: first")])]);
  await comments();
  expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine");
  expect($<HTMLTextAreaElement>(thread("other"))!.value).toBe("");
  expect(document.querySelectorAll(".comment-reply-waits").length, "the thread shows that a reply waits").toBeGreaterThan(0);
});

it.each([
  ["gone", () => [block("p", "first then last", [block("other", "Needle two\ntine.quote:: last")])]],
  ["there twice", () => [block("p", "first then last", [block("other", THREAD), block("twin", THREAD)])]],
])("a reply whose comment is %s waits in the list only, and a notice names it", async (_how, blocks) => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  killed();
  await start(blocks());
  draw(() => <CommentSurface main page={loadedPage("P")}><For each={loadedPage("P")?.roots}>{(root) => <Block id={root} />}</For></CommentSurface>);
  await vi.waitFor(() => expect($(thread("other"))).not.toBeNull());
  expect([...document.querySelectorAll<HTMLTextAreaElement>("textarea.comment-reply-draft")].map((box) => box.value).join("")).toBe("");
  await announceKeptTexts();
  expect(toasts()).toHaveLength(1);
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
});

it("the comment deleted while Tine runs: the reply is in no other box and stays in the list", async () => {
  await comments();
  type(thread("thread"), "mine");
  deleteBlock(id("thread"));
  await wait(20);
  expect($<HTMLTextAreaElement>(thread("other"))!.value).toBe("");
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
});

it("a waiting reply, formula or query brings no notice when the graph is opened", async () => {
  await comments();
  type(thread("thread"), "mine");
  await formula("edit")();
  type("textarea.formula-editor-textarea", "owner + 1");
  await flushKeptTexts();
  killed();
  await start();
  await announceKeptTexts();
  expect(waitingTexts()).toHaveLength(2);
  expect(toasts()).toEqual([]);
});

it("a sent reply is in the page once, and its text goes only when the page is saved", async () => {
  localStorage.setItem("tine.comment-name-asked", "1");
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  $(thread("thread"))!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  await wait(20);
  const ask = $<HTMLInputElement>(".comment-name-prompt input");
  if (ask) { ask.value = "Ann"; ask.dispatchEvent(new Event("input", { bubbles: true })); ask.form?.requestSubmit(); }
  await vi.waitFor(() => expect(node(id("thread")).children).toHaveLength(1));
  expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("");
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
  expect(JSON.stringify(file.blocks), "saved before its copy went").toContain("mine");
});

it("a saved formula takes its draft with it", async () => {
  await formula("edit")();
  type("textarea.formula-editor-textarea", "owner + 1");
  await flushKeptTexts();
  expect($<HTMLButtonElement>(".formula-editor-btn.primary")!.disabled).toBe(false);
  $<HTMLFormElement>(".formula-editor form")!.requestSubmit();
  expect($(".formula-editor")).toBeNull();
  expect(node(id("table")).raw).toContain("owner + 1");
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
  expect(JSON.stringify(file.blocks)).toContain("owner + 1");
});

it("a text that cannot be written holds a close, by name; one that is written does not", async () => {
  await comments();
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  type(thread("thread"), "mine");
  const full = vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));
  expect(await safeClose.prepare()).toBe("rejected");
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(confirm.mock.calls[0][0]).toContain("P");
  safeClose.reset(); closeUnsavedRecovery();
  expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine");
  full.mockRestore();
  expect(await safeClose.prepare()).toBe("accepted");
  expect(confirm).toHaveBeenCalledTimes(1);
});

it("typing in a block writes nothing to the store", async () => {
  const keep = vi.spyOn(backend(), "keepText");
  for (let n = 0; n < 100; n++) setRaw(id("row"), `Row ${"x".repeat(n)}\nowner:: old`);
  await flushAll();
  expect(keep).not.toHaveBeenCalled();
});

it("Throw away in the list asks, removes the one shown and leaves the other", async () => {
  await comments();
  type(thread("thread"), "one");
  type(thread("other"), "two");
  await flushKeptTexts();
  openUnsavedRecovery();
  const list = document.createElement("div");
  document.body.append(list);
  const close = render(() => <Show when={true}><UnsavedRecovery /></Show>, list);
  await vi.waitFor(() => expect(document.querySelectorAll(".kept-text-entry")).toHaveLength(2));
  const entry = [...document.querySelectorAll(".kept-text-entry")].find((one) => one.querySelector("pre")!.textContent === "one")!;
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValueOnce(false).mockResolvedValue(true);
  [...entry.querySelectorAll("button")].at(-1)!.click();
  await wait(20);
  expect(await files()).toEqual(["one", "two"]);
  [...entry.querySelectorAll("button")].at(-1)!.click();
  await vi.waitFor(async () => expect(await files()).toEqual(["two"]));
  expect(confirm).toHaveBeenCalledTimes(2);
  close();
});

it("the command Unsaved work opens the list", async () => {
  const list = document.createElement("div");
  document.body.append(list);
  const close = render(() => <UnsavedRecovery />, list);
  expect($(".unsaved-recovery-panel")).toBeNull();
  expect(runGlobalCommand("ui/unsaved-work")).toBe(true);
  await vi.waitFor(() => expect($(".unsaved-recovery-panel")).not.toBeNull());
  close();
});

const ID = "6507cd0f-0000-4000-8000-000000000001";
const named = (raw: string) => `${raw}\nid:: ${ID}`;
/** The lookup of block references: where the block with `ID` is, if it is anywhere. */
const found = (on: string | null) => vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) => ids.map((asked) =>
  on !== null && asked === ID ? { page: on, kind: "page", path: `pages/${on}.md`, blocks: [block("thread", named(THREAD))] } as unknown as RefGroup : null));
const drawOn = async (name: string, which: string) => {
  draw(() => <CommentSurface main page={loadedPage(name)}><For each={loadedPage(name)?.roots}>{(root) => <Block id={root} />}</For></CommentSurface>);
  await vi.waitFor(() => expect($(thread(which))).not.toBeNull());
};
const panel = () => {
  openUnsavedRecovery();
  const list = document.createElement("div");
  document.body.append(list);
  return render(() => <UnsavedRecovery />, list);
};
const buttons = () => [...document.querySelectorAll<HTMLButtonElement>(".unsaved-recovery-panel button")].map((button) => button.textContent);

it.each(["Renamed", "Another page"])("a reply to a block with an id:: is in its thread on the page “%s”, also when the block's text changed", async (name) => {
  await start([block("p", "first then last", [block("thread", named(THREAD))])]);
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  const [{ place }] = (await backend().keptTexts("g")).texts;
  expect(place).toEqual({ kind: "reply", at: { on: "block", page: "P", kind: "page", id: ID } });
  killed();
  found(name);
  await start([block("q", "above"), block("p", "first then last", [block("other", THREAD), block("thread", named("Changed\ntine.quote:: first"))])], name);
  await drawOn(name, "thread");
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine"));
  expect($<HTMLTextAreaElement>(thread("other"))!.value).toBe("");
  await announceKeptTexts();
  expect(toasts(), "its place is known").toEqual([]);
});

it("a block with an id:: that is on no loaded page: Unsaved work opens the page it is on now; gone, it says so", async () => {
  await start([block("p", "first then last", [block("thread", named(THREAD))])]);
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  killed();
  const lookup = found("Elsewhere");
  await start([block("new", "nothing of it")]);
  let close = panel();
  await vi.waitFor(() => expect(buttons()).toContain("Open page"));
  expect(document.body.textContent).not.toContain("can't tell where this belongs");
  close();
  lookup.mockRestore();
  killed();
  found(null);
  await start([block("twin", THREAD)]);
  close = panel();
  await vi.waitFor(() => expect(document.body.textContent).toContain("can't tell where this belongs"));
  expect(buttons()).not.toContain("Open page");
  close();
});

it("a place says in words whether it is a block or a page", async () => {
  await formula("add")();
  type("textarea.formula-editor-textarea", "1");
  await flushKeptTexts();
  expect((await backend().keptTexts("g")).texts[0].place).toMatchObject({ at: { on: "block", raw: expect.stringContaining("Table") } });
  $<HTMLButtonElement>(".formula-editor-btn:not(.primary)")!.click();
  closeFormulaEditor();
  openFormulaEditor({ mode: "add", ownerId: "none", schemaPage: "P", x: 10, y: 10, expr: "", formulas: [], fields: [] });
  await wait(20);
  type("textarea.formula-editor-textarea", "2");
  await flushKeptTexts();
  expect((await backend().keptTexts("g")).texts.map(({ place }) => place)).toMatchObject([{ at: { on: "page", page: "P", kind: "page" } }]);
});

it("Unsaved work with only such texts speaks of no page that failed to save and offers no Retry; with none it does as before", async () => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  let close = panel();
  await wait(50);
  expect(document.querySelectorAll(".kept-text-entry")).toHaveLength(1);
  expect($(".unsaved-recovery-panel")!.textContent).not.toMatch(/affected page/);
  expect(buttons()).not.toContain("Retry saving");
  expect(buttons()).toContain("Keep working");
  close();
  await dropText(waitingTexts()[0].id);
  close = panel();
  await vi.waitFor(() => expect($(".unsaved-recovery-panel")!.textContent).toMatch(/affected page/));
  expect(buttons()).toContain("Retry saving");
  close();
});

it("a text of a newer Tine is in the list with Copy and Throw away, and in no box", async () => {
  await backend().keepText("g", { id: "newer.json", rev: "n", place: null, text: "from tomorrow", at: 1 }, []);
  await loadKeptTexts();
  await comments();
  expect([...document.querySelectorAll<HTMLTextAreaElement>("textarea.comment-reply-draft")].map((box) => box.value).join("")).toBe("");
  const close = panel();
  await vi.waitFor(() => expect($(".kept-text-entry pre")?.textContent).toBe("from tomorrow"));
  expect($(".unsaved-recovery-panel [role=alert]")).toBeNull();
  expect([...document.querySelectorAll(".kept-text-entry button")].map((button) => button.textContent)).toEqual(["Copy draft", "Throw away"]);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  [...document.querySelectorAll<HTMLButtonElement>(".kept-text-entry button")].at(-1)!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  close();
});

it("another window names a capture anew while Throw away asks about the older one: the newer stays and is shown", async () => {
  const titled = (title: string) => ({ id: "c.json", rev: title, place: { kind: "capture", title }, text: "- milk", at: 1 });
  await backend().keepText(null, titled("Monday"), []);
  const close = panel();
  await vi.waitFor(() => expect($(".kept-text-entry h4")?.textContent).toContain("Monday"));
  let answer!: (sure: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((done) => { answer = done; }));
  [...document.querySelectorAll<HTMLButtonElement>(".kept-text-entry button")].at(-1)!.click();
  await backend().keepText(null, titled("Tuesday"), ["Monday"]);
  await vi.waitFor(() => expect($(".kept-text-entry h4")!.textContent).toContain("Tuesday"), { timeout: 3000 });
  answer(true);
  await wait(50);
  expect((await backend().keptTexts(null)).texts.map(({ rev }) => rev)).toEqual(["Tuesday"]);
  expect($(".kept-text-entry h4")!.textContent).toContain("Tuesday");
  await backend().dropKeptText(null, "c.json", ["Tuesday"]);
  close();
});

it("a key typed while the pages are being saved is in its file before a close goes on", async () => {
  await comments();
  type(thread("thread"), "A");
  await flushKeptTexts();
  setRaw(id("row"), "Row two\nowner:: old");
  const submit = backend().pageSaveNow.bind(backend());
  let typed = false;
  vi.spyOn(backend(), "pageSaveNow").mockImplementation(async (...args) => {
    await wait(30);
    if (!typed) { typed = true; type(thread("thread"), "AB"); }
    return submit(...args);
  });
  expect(await safeClose.prepare()).toBe("accepted");
  expect(typed).toBe(true);
  expect(await files()).toEqual(["AB"]);
});

const boxes = () => Object.fromEntries([...document.querySelectorAll<HTMLTextAreaElement>("textarea.comment-reply-draft")].map((box) => [box.dataset.replyRoot, box.value]));
const alike = () => [block("p", "first then last", [block("thread", THREAD), block("twin", THREAD)])];

it("a deleted comment: its reply never goes to one that reads the same, also after a restart, and is back with Undo", async () => {
  await start(alike());
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  deleteBlock(id("thread"));
  await wait(20);
  expect(boxes()).toEqual({ [id("twin")]: "" });
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
  undo();
  await vi.waitFor(() => expect(boxes()).toEqual({ [id("thread")]: "mine", [id("twin")]: "" }));
  deleteBlock(id("thread"));
  await wait(20);
  await flushKeptTexts();
  killed();
  await start([block("p", "first then last", [block("twin", THREAD)])]);
  await drawOn("P", "twin");
  await wait(20);
  expect(boxes()).toEqual({ [id("twin")]: "" });
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
});

it("a reply to one of two comments that read the same: after the other start it is in neither", async () => {
  await start(alike());
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  killed();
  await start([block("p", "first then last", [block("twin", THREAD)])]);
  await drawOn("P", "twin");
  await wait(20);
  expect(boxes()).toEqual({ [id("twin")]: "" });
  await announceKeptTexts();
  expect(toasts()).toHaveLength(1);
});

it("a commented block moved to another page takes the reply along, also over a restart", async () => {
  second = { id: "pages/Q.md", rev: "q0", name: "Q", title: "Q", kind: "page", format: "md", pre_block: null, blocks: [block("q", "there")] } as unknown as PageRead;
  loadSingle(structuredClone(second));
  loadSingle(structuredClone(file));
  await comments();
  type(thread("thread"), "mine");
  expect(await moveBlocksRelative([id("p")], id("q"), "after")).toBe(true);
  await vi.waitFor(() => expect(node(id("thread")).page).toBe("Q"));
  dispose?.();
  await drawOn("Q", "thread");
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine"));
  type(thread("thread"), "mine, more");
  await flushKeptTexts();
  expect((await backend().keptTexts("g")).texts.map(({ place }) => place)).toMatchObject([{ at: { page: "Q", raw: THREAD } }]);
  killed();
  await start([block("there", "there"), block("p", "first then last", [block("thread", THREAD)])], "Q");
  await drawOn("Q", "thread");
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine, more"));
});

it("of two replies that wait for a comment the newest is shown; editing the comment is no typing and changes neither", async () => {
  const at = { on: "block", page: "P", kind: "page", raw: THREAD };
  await backend().keepText("g", { id: "older.json", rev: "o", place: { kind: "reply", at }, text: "older", at: 1 }, []);
  await backend().keepText("g", { id: "newer.json", rev: "n", place: { kind: "reply", at }, text: "newer", at: 2 }, []);
  await loadKeptTexts();
  await comments();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("newer"));
  setRaw(id("thread"), "Needle one, edited\ntine.quote:: first");
  await wait(20);
  await flushKeptTexts();
  expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("newer");
  const kept = (await backend().keptTexts("g")).texts;
  expect(kept.map(({ text, at }) => [text, at]).sort()).toEqual([["newer", 2], ["older", 1]]);
  expect(kept.map(({ rev }) => rev).sort(), "where they belong is written with the next key").toEqual(["n", "o"]);
});

it("an open reply box has one text: sent or thrown away it is empty, and the second one waits for the next opening", async () => {
  const at = { on: "block", page: "P", kind: "page", raw: THREAD };
  await backend().keepText("g", { id: "older.json", rev: "o", place: { kind: "reply", at }, text: "older", at: 1 }, []);
  await loadKeptTexts();
  await comments();
  const field = $<HTMLTextAreaElement>(thread("thread"))!;
  field.focus();
  expect(field.value).toBe("older");
  await backend().keepText("g", { id: "newer.json", rev: "n", place: { kind: "reply", at }, text: "newer", at: 2 }, []);
  await loadKeptTexts();
  expect(field.value, "another window's text does not come into an open box").toBe("older");
  type(thread("thread"), "older, longer");
  await flushKeptTexts();
  expect(await files()).toEqual(["newer", "older, longer"]);
  type(thread("thread"), "");
  await flushKeptTexts();
  expect(field.value).toBe("");
  expect(await files()).toEqual(["newer"]);
  field.blur();
  field.focus();
  expect(field.value).toBe("newer");
});

it("two texts whose files have one name, of the graph and of the device, are two entries, and each is thrown away in its own folder", async () => {
  await backend().keepText("g", { id: "same.json", rev: "g", place: { kind: "query", at: null, saved: "x" }, text: "of the graph", at: 1 }, []);
  await backend().keepText(null, { id: "same.json", rev: "d", place: { kind: "css", global: true, saved: "" }, text: "of the device", at: 2 }, []);
  await loadKeptTexts();
  await loadKeptTexts();
  expect(waitingTexts().map(({ text }) => text)).toEqual(["of the device", "of the graph"]);
  await dropText(waitingTexts()[1].id);
  expect(await files()).toEqual([]);
  expect((await backend().keptTexts(null)).texts.map(({ text }) => text)).toEqual(["of the device"]);
  await dropText(waitingTexts()[0].id);
  expect((await backend().keptTexts(null)).texts).toEqual([]);
});

const send = async () => {
  localStorage.setItem("tine.comment-name-asked", "1");
  $(thread("thread"))!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  await wait(20);
  const ask = $<HTMLInputElement>(".comment-name-prompt input");
  if (ask) { ask.value = "Ann"; ask.dispatchEvent(new Event("input", { bubbles: true })); ask.form?.requestSubmit(); }
  await vi.waitFor(() => expect(node(id("thread")).children).toHaveLength(1));
};

it.each(["the version in the file is taken", "it is undone"])("a sent reply whose page could not be saved, and then %s: it stays kept", async (how) => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  file = { ...file, rev: "outside", blocks: [...file.blocks, block("outside", "written outside")] } as PageRead;
  await send();
  await vi.waitFor(() => expect(isConflicted("P")).toBe(true), { timeout: 3000 });
  if (how === "it is undone") undo();
  expect(await resolveConflict("P", how === "it is undone" ? "mine" : "disk")).toBe(true);
  await flushKeptTexts();
  expect(JSON.stringify(file.blocks)).not.toContain("mine");
  expect(await files()).toEqual(["mine"]);
  killed();
  await start();
  await comments();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine"));
});

it("the formula was changed after its draft was begun: the box says so before it is saved over", async () => {
  await formula("edit")();
  type("textarea.formula-editor-textarea", "owner + 1");
  await flushKeptTexts();
  closeFormulaEditor();
  setRaw(id("table"), "Table\ntine.view:: table\ntine.formula.sum:: owner * 2");
  openFormulaEditor({ mode: "edit", ownerId: id("table"), x: 10, y: 10, expr: "owner * 2", formulas: [["sum", "owner * 2"]], fields: [], name: "sum", home: { kind: "block", id: id("table") } });
  await wait(20);
  expect($(".kept-draft-notice")?.textContent).toContain("changed");
});

/** Another program wrote the page, and it is loaded anew. */
const outside = (blocks: BlockDto[], name = "P") => {
  file = { ...file, id: `pages/${name}.md`, name, title: name, rev: `outside-${Math.random()}`, blocks } as PageRead;
  loadSingle(structuredClone(file));
};

it("a sent reply that the file holds ends, also when the page is loaded anew before the save is confirmed", async () => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  const ask = backend().pageWait.bind(backend());
  let held = true;
  vi.spyOn(backend(), "pageWait").mockImplementation(async (...args) => { while (held) await wait(10); return ask(...args); });
  await send();
  await vi.waitFor(() => expect(JSON.stringify(file.blocks)).toContain("mine"), { timeout: 3000 });
  outside([block("above", "written outside"), ...file.blocks]);
  held = false;
  await vi.waitFor(async () => expect(await files()).toEqual([]), { timeout: 3000 });
});

it("a sent reply that is undone before the page could be saved is back in its box at once", async () => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  file = { ...file, rev: "outside", blocks: [...file.blocks, block("outside", "written outside")] } as PageRead;
  await send();
  await vi.waitFor(() => expect(isConflicted("P")).toBe(true), { timeout: 3000 });
  expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("");
  undo();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine"), { timeout: 3000 });
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
});

it("another comment comes to the place of the one under a mounted box: the reply is not in it and cannot be sent there", async () => {
  await comments();
  type(thread("thread"), "mine");
  $<HTMLTextAreaElement>(thread("thread"))!.blur();
  await flushKeptTexts();
  outside([block("p", "first then last", [block("thread", "Needle three\ntine.quote:: last"), block("other", "Needle two\ntine.quote:: last")])]);
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe(""));
  $<HTMLTextAreaElement>(thread("thread"))!.focus();
  expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("");
  $(thread("thread"))!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  await wait(30);
  expect(node(id("thread")).children).toHaveLength(0);
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
});

it("a comment that was moved to another page and deleted there: its reply does not go to a block that gets its key", async () => {
  second = { id: "pages/Q.md", rev: "q0", name: "Q", title: "Q", kind: "page", format: "md", pre_block: null, blocks: [block("q", "there")] } as unknown as PageRead;
  loadSingle(structuredClone(second));
  loadSingle(structuredClone(file));
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  expect(await moveBlocksRelative([id("p")], id("q"), "after")).toBe(true);
  await vi.waitFor(() => expect(node(id("thread")).page).toBe("Q"));
  await flushAll();
  deleteBlock(id("p"));
  await flushAll();
  outside([block("p", "first then last", [block("thread", "Needle three\ntine.quote:: first")])]);
  dispose?.();
  await drawOn("P", "thread");
  await wait(20);
  expect(boxes()).toEqual({ [id("thread")]: "" });
  undo();
});

it("a comment with an id:: that was deleted, and comes back with the page: the reply is in its thread, also after a restart", async () => {
  found(null);
  await start([block("p", "first then last", [block("thread", named(THREAD)), block("other", "Needle two\ntine.quote:: last")])]);
  const before = structuredClone(file.blocks);
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  deleteBlock(id("thread"));
  await wait(20);
  await flushKeptTexts();
  expect((await backend().keptTexts("g")).texts[0].place).toMatchObject({ at: { on: "block", id: ID } });
  await flushAll();
  outside(before);
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))?.value).toBe("mine"));
  killed();
  await start([block("p", "first then last", [block("thread", named(THREAD))])]);
  await comments();
  await vi.waitFor(() => expect($<HTMLTextAreaElement>(thread("thread"))!.value).toBe("mine"));
});

it("following a block writes nothing; the next key writes where the block is by then", async () => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  const keep = vi.spyOn(backend(), "keepText");
  setRaw(id("thread"), "Needle one, edited\ntine.quote:: first");
  await wait(20);
  await flushKeptTexts();
  expect(keep).not.toHaveBeenCalled();
  type(thread("thread"), "mine, more");
  await flushKeptTexts();
  expect((await backend().keptTexts("g")).texts.map(({ place }) => place)).toMatchObject([{ at: { raw: "Needle one, edited\ntine.quote:: first" } }]);
});

it("the block under an open formula box becomes another one: the box goes away and nothing is written there", async () => {
  await formula("edit")();
  type("textarea.formula-editor-textarea", "owner + 1");
  await flushKeptTexts();
  outside([page()[0], block("table", "Another table\ntine.view:: table\ntine.formula.sum:: other"), page()[2]]);
  await vi.waitFor(() => expect($(".formula-editor")).toBeNull());
  expect(node(id("table")).raw).toContain("tine.formula.sum:: other");
  expect(waitingTexts().map(({ text }) => text)).toEqual(["owner + 1"]);
});

it("a saved formula that is undone before the page could be saved waits again, and is offered when the box is opened", async () => {
  await formula("edit")();
  type("textarea.formula-editor-textarea", "owner + 1");
  file = { ...file, rev: "outside", blocks: [...file.blocks, block("outside", "written outside")] } as PageRead;
  $<HTMLFormElement>(".formula-editor form")!.requestSubmit();
  await vi.waitFor(() => expect(isConflicted("P")).toBe(true), { timeout: 3000 });
  expect(waitingTexts()).toEqual([]);
  undo();
  await vi.waitFor(() => expect(waitingTexts().map(({ text }) => text)).toEqual(["owner + 1"]), { timeout: 3000 });
  await flushKeptTexts();
  expect(await files()).toEqual(["owner + 1"]);
  await formula("edit")();
  expect($<HTMLTextAreaElement>("textarea.formula-editor-textarea")!.value).toBe("owner + 1");
});

it("a comment is copied, the first one deleted, and the page comes in from outside: the reply is not at the copy", async () => {
  await comments();
  type(thread("thread"), "mine");
  await flushKeptTexts();
  const copy = insertEmptyChildBlock(id("p"), 0)!;
  setRaw(copy, THREAD);
  deleteBlock(id("thread"));
  await wait(20);
  expect(Object.values(boxes()).join("")).toBe("");
  await flushAll();
  outside([block("above", "written outside"), ...file.blocks]);
  await wait(50);
  expect(node(copy), "the copy is there").toBeTruthy();
  expect(Object.values(boxes()).join("")).toBe("");
  expect(waitingTexts().map(({ text }) => text)).toEqual(["mine"]);
});

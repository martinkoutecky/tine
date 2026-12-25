// Every block and every answer row carries the page clock's number of when it was made or read, through each way it is
// copied, moved or made anew, so a command that waited never takes a missing number for "unchanged".
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { ContextMenu } from "./actions/ContextMenu";
import { beginDrag } from "./actions/blockGestures";
import { copyBlockOutline } from "./actions/clipboard";
import { clearSelection, cycleSelectionTasks, deleteSelection, extendSelectionTo, indentSelection, moveSelection, moveSelectionItems, outdentSelection, selectBlock, setSelectionHeading, topSelected } from "./actions/selection";
import { installDiskHost } from "./diskHost.test.support";
import { answerRead, beginPageHeaderEdit, buildClipboardPayload, clearClipboardPayload, deleteBlock, endEdit, ensurePageLoaded, finishPageHeaderEdit, heldBlocks, insertEmptyChildBlock, liveWriteTarget, loadFeed, loadRoutedPage, loadedPage, pasteClipboardPayload, peekClipboardPayload, recordingTarget, redo, resetStore, resolveResultRow, ResultsTicket, setRaw, startEditing, undo } from "./document";
import { corePage, type CorePage } from "./document/coreKeys.test.support";
import { bindTestHost, mailPage } from "./document/host/wiring.test.support";
import { doc } from "./document/model";
import { forgetPage, installPageContent, reloadPage } from "./document/workingSet";
import { setGraphMeta } from "./graphSession";
import { t } from "./i18n";
import { backend } from "./interface/backend";
import type { PaneRouter } from "./navigation";
import type { QueryRoute } from "./navigation/routeTypes";
import { resultRow } from "./query/queryResultIdentity";
import { resetSharedQueryResultsForTests } from "./query/queryResultCache";
import { QueryWorkspace } from "./query/QueryWorkspace";
import { createMembershipResource } from "./query/resultMembership";
import { copyTargetBlockRefs, duplicateTargetBlocks, insertChildIntoTarget, mergeSelectedBlocks, removeAuthor, runSetDepth, setTargetChildrenCollapsed } from "./references/blockRefActions";
import { TodaySections } from "./references/view/TodaySections";
import { blockRunResult } from "./tests/queryReadingsTestkit";
import { initParser } from "./text/parse";
import { setToasts, toasts } from "./toasts";
import type { PageDto, RefGroup, WireGroup } from "./types";
import { agendaTql, closeContextMenu, exportModal, openContextMenu, openSheetCellContextMenu, setExportModal } from "./ui";

beforeAll(initParser);
let core: CorePage | undefined;
afterEach(() => {
  vi.restoreAllMocks(); closeContextMenu(); clearClipboardPayload(); clearSelection(); setExportModal(null); resetSharedQueryResultsForTests();
  resetStore(); setGraphMeta(null); setToasts([]); document.body.replaceChildren(); core?.graph.free(); core = undefined;
});

const shown = (ids: readonly string[] = loadedPage("P")!.roots, depth = 0): string[] =>
  ids.flatMap(id => [`${"  ".repeat(depth)}${doc.byId[id].raw}`, ...shown(doc.byId[id].children, depth + 1)]);
const key = (raw: string) => { const all = Object.values(doc.byId).filter(node => node.raw === raw); expect(all, raw).toHaveLength(1); return all[0].id; };
const messages = () => toasts().map(toast => toast.message);
const told = () => messages().includes(t("document-block-changed"));
const open = async (text: string) => { core = await corePage("pages/P.md", text); loadRoutedPage(core.read() as never); };
const outside = (text: string) => reloadPage(core!.outside(text) as never);
const mount = (view: () => unknown) => render(view as never, document.body.appendChild(document.createElement("div")));
const block = (id: string, raw: string) => ({ id, raw, collapsed: false, children: [] });
const page = (name: string, blocks: ReturnType<typeof block>[], rev: string | null = "r0") =>
  ({ name, kind: "page", title: name, pre_block: null, blocks, format: "md", ...(rev && { id: `pages/${name}.md` }), rev }) as unknown as PageDto & { id: string };
/** Another page comes into memory: the page clock moves on. */
const otherPage = () => { expect(ensurePageLoaded(page("Other", [block("o", "o")]))).toBeNull(); };
/** The page as the host answers with it now. */
const wire = (): WireGroup => ({ page: "P", kind: "page", path: "pages/P.md", blocks: core!.read().blocks });
const button = (text: string) => {
  const found = [...document.querySelectorAll<HTMLElement>("button")].find(item => item.textContent === text);
  expect(found, text).toBeDefined();
  found!.click();
};

describe("Delete column names the cells it was opened on", () => {
  const grid = (...rows: string[][]) => "- g\n  tine.view:: grid\n" + rows.map(([row, ...cells]) => `\t- ${row}\n` + cells.map(cell => `\t\t- ${cell}\n`).join("")).join("");
  const from = grid(["r1", "a1", "b1", "c1"], ["r2", "a2", "b2", "c2"]);
  const attempt = async (start: string, after: string) => {
    await open(start);
    const dispose = mount(() => <ContextMenu />);
    openSheetCellContextMenu(1, 1, key("b1"), { rowId: key("r1"), column: true }, "main");
    outside(after);
    const before = shown();
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === t("context-menu-ui-delete-column"))!.click();
    dispose();
    return before.filter(line => !shown().includes(line)).map(line => line.trim());
  };
  it.each([
    ["the cell before it goes", from, grid(["r1", "a1", "b1", "c1"], ["r2", "b2", "c2"])],
    ["two cells of a row change places", from, grid(["r1", "a1", "b1", "c1"], ["r2", "b2", "a2", "c2"])],
    ["its cell in another row goes", from, grid(["r1", "a1", "b1", "c1"], ["r2", "a2", "c2"])],
    ["a block of the page becomes a row", `${from}- m\n\t- m1\n\t- m2\n`, grid(["r1", "a1", "b1", "c1"], ["r2", "a2", "b2", "c2"], ["m", "m1", "m2"])],
  ])("%s: no other cell is removed, and the user is told", async (_, start, after) => {
    expect(await attempt(start, after)).toEqual([]);
    expect(told()).toBe(true);
  });
  it("a cell of another column is edited: the column goes", async () => {
    expect(await attempt(from, grid(["r1", "a1", "b1", "c1"], ["r2", "a2 edited", "b2", "c2"]))).toEqual(["b1", "b2"]);
    expect(told()).toBe(false);
  });
});

describe("a result read after another program's change acts", () => {
  const changes = [["rewritten", "- TODO a2\n- c\n"], ["one of two equal ones, and a line came", "- TODO a\n- c\n- TODO a\n- new\n"]] as const;
  const result = (blocks: WireGroup[]) => ({ rev: "1", answer: blockRunResult(blocks) });
  it.each(changes)("in the query workspace, its block %s: checkbox and Copy", async (_, to) => {
    await open("- TODO a\n- c\n- TODO a\n");
    outside(to);
    const { path, page, kind, blocks } = wire();
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({ query: { anchor: "block", filter: { kind: "true" }, diagnostics: [], source: { kind: "og", original: "" } }, view: {} } as never);
    vi.spyOn(backend(), "queryRun").mockResolvedValue(result([{ path, page, kind, blocks: [blocks[0]] }]));
    const route: QueryRoute = { kind: "query", id: "numbers", sourceKind: "dsl", source: "(task TODO)", presentation: "search" };
    const dispose = mount(() => <QueryWorkspace route={route} router={{ route: () => route } as unknown as PaneRouter} />);
    try {
      const box = () => document.querySelector<HTMLElement>(".block-task-checkbox, .block-checkbox");
      await vi.waitFor(() => expect(box()).not.toBeNull());
      button(t("query-calm-select")); button(t("query-calm-copy"));
      await vi.waitFor(() => expect(exportModal() ?? messages()[0]).toBeTruthy());
      expect(exportModal()).toBeTruthy();
      box()!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(shown()[0]).toContain("DONE"));
      expect(messages()).toEqual([]);
    } finally { dispose(); }
  });
  it("in the agenda under today's journal: its checkbox", async () => {
    await open("- TODO a\n- c\n");
    outside("- TODO a2\n- c\n");
    vi.spyOn(backend(), "parseQuery").mockImplementation(async text => ({ query: { anchor: text === agendaTql() ? "block" : "page", filter: { kind: "true" }, diagnostics: [], source: { kind: "tql", original: text } }, view: {} }) as never);
    const { path, page, kind, blocks } = wire();
    vi.spyOn(backend(), "queryRun").mockImplementation(async query => query.anchor === "block" ? result([{ path, page, kind, blocks: [blocks[0]] }])
      : { rev: "1", answer: { anchor: "page", pages: [], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 0, exceeded: false } });
    const dispose = mount(() => <TodaySections today="Today" />);
    try {
      const box = () => document.querySelector<HTMLElement>(".agenda-block .block-task-checkbox, .agenda-block .block-checkbox");
      await vi.waitFor(() => expect(box()).not.toBeNull());
      for (const type of ["mousedown", "click"]) box()!.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(shown()[0]).toContain("DONE"));
      expect(messages()).toEqual([]);
    } finally { dispose(); }
  });
});

describe("an answer kept and taken up again keeps the time of its read", () => {
  const row = (group: RefGroup) => resolveResultRow(resultRow(group, group.blocks[0]), "block");
  it("by the result list, before the newer answer is due", async () => {
    await open("- P\n\t- a\n- P\n\t- b\n");
    const [revision, setRevision] = createSignal(0);
    const load = vi.fn(() => answerRead(async () => ({ rev: "1", answer: [wire()] })));
    let answer!: () => RefGroup[] | undefined;
    const dispose = mount(() => {
      [answer] = createMembershipResource(() => "q", () => "q", load, () => false, () => true, true, revision, { due: () => 0n });
      return <i>{answer()?.length}</i>;
    });
    await vi.waitFor(() => expect(answer()).toBeDefined());
    expect(row(answer()![0])).not.toBeNull();
    outside("- P\n\t- b\n- P\n\t- a\n");
    setRevision(1);
    await new Promise(done => setTimeout(done, 10));
    expect(load).toHaveBeenCalledTimes(1);
    expect(row(answer()![0])).toBeNull();
    dispose();
  });
  it("by the ticket itself", async () => {
    await open("- a\n- c\n- a\n");
    const answer = await answerRead(async () => [wire()]);
    vi.spyOn(ResultsTicket, "settled").mockReturnValue(true);
    expect(ResultsTicket.capture().adopt(answer)).toBe(answer);
    expect(row(answer[0])).not.toBeNull();
    outside("- a\n- c\n- a\n- new\n");
    expect(ResultsTicket.capture().adopt(answer)).toBe(answer);
    expect(row(answer[0])).toBeNull();
  });
  it("and the number stands on a new group, not in the host's answer", async () => {
    await open("- a\n");
    const answer = Object.freeze([Object.freeze(wire())]) as WireGroup[], [read] = await answerRead(async () => answer);
    expect(read.blocks).toBe(answer[0].blocks);
    expect("readAt" in answer[0]).toBe(false);
  });
});

describe("a block cut and pasted is the block it was", () => {
  let files: Map<string, PageDto>;
  beforeEach(async () => {
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids => ids.map(() => null));
    const pages = [page("P", [block("x", "x"), block("y", "y")]), page("T", [block("host", "host")])];
    loadFeed(pages); setGraphMeta({ root: "/graph" } as never);
    files = new Map(pages.map(dto => [dto.name, structuredClone(dto)]));
    let rev = 0;
    installDiskHost(await bindTestHost(), { read: (_key, name) => files.get(name) ?? null,
      write: (id, dto) => { const at = `w${++rev}`; files.set(dto.name, { ...dto, id, rev: at } as never); return at; } });
  });
  const rewritten = () => { const theirs = page("P", [block("x", "theirs"), block("y", "y")], "r1"); files.set("P", theirs); reloadPage(theirs as never); };
  const move = async (target: string) => {
    await copyBlockOutline("cut", "- x", buildClipboardPayload(["x"])!);
    deleteBlock("x");
    await pasteClipboardPayload(target, peekClipboardPayload()!);
  };
  it.each(["y", "host"])("rewritten elsewhere before, pasted after %s: a recording, a late write and Delete do nothing", async target => {
    const memo = recordingTarget("x"), late = liveWriteTarget("x", "block"), may = heldBlocks();
    rewritten();
    await move(target);
    expect(doc.byId.x?.raw).toBe("theirs");
    expect([memo.append("spoken"), late(), may(["x"], "tree")]).toEqual([false, null, false]);
  });
  it.each(["y", "host"])("moved by the user alone while another page was opened, pasted after %s: they go on, also after Undo and Redo", async target => {
    const memo = recordingTarget("x"), late = liveWriteTarget("x", "block"), may = heldBlocks();
    otherPage();
    await move(target);
    expect([doc.byId.x?.raw, late(), may(["x"], "tree")]).toEqual(["x", "x", true]);
    undo(); redo();
    expect(late()).toBe("x");
    expect(memo.append("spoken")).toBe(true);
  });
  it("rewritten elsewhere, then removed and put back by Undo: a late write does nothing", async () => {
    const late = liveWriteTarget("x", "block");
    rewritten();
    deleteBlock("x"); undo();
    expect(doc.byId.x?.raw).toBe("theirs");
    expect(late()).toBeNull();
  });
});

describe("a block made anew under its key", () => {
  it("a page header emptied and put back by Undo: a late write goes on", async () => {
    await open("alias:: x\n\n- a\n");
    const header = beginPageHeaderEdit("P")!;
    const late = liveWriteTarget(header, "block"), marks = () => [doc.byId[header].givenAt, doc.byId[header].underAt], was = marks();
    otherPage();
    setRaw(header, ""); finishPageHeaderEdit(header);
    expect(doc.byId[header]).toBeUndefined();
    undo();
    expect(doc.byId[header]?.raw).toBe("alias:: x");
    expect(marks()).toEqual(was);
    expect(late()).toBe(header);
  });
  it("the first own save of a new page, while another was opened: a recording goes on, in the same page object", () => {
    loadRoutedPage(page("N", [block("n", "n")], null));
    const memo = recordingTarget("n"), instance = loadedPage("N");
    otherPage();
    installPageContent("N", page("N", [block("n", "n")], "1"), "pages/N.md", true);
    expect([loadedPage("N")!.id, loadedPage("N") === instance]).toEqual(["pages/N.md", true]);
    expect(memo.append("spoken")).toBe(true);
  });
  it("a page let go and read again: a late write does nothing, a row of an earlier answer shows its block", async () => {
    await open("- a\n- b\n");
    const late = liveWriteTarget(key("b"), "block"), [group] = await answerRead(async () => [wire()]);
    forgetPage("P"); loadRoutedPage(core!.read() as never);
    expect(late()).toBeNull();
    expect(resolveResultRow(resultRow(group, group.blocks[1]), "block")?.raw).toBe("b");
  });
  it("a draft kept through a crash, which the host answers the page's Open with: no late write reaches a block it rewrote", async () => {
    const file = page("P", [block("a", "a"), block("b", "b")]);
    loadRoutedPage(file as never);
    const host = await bindTestHost(), late = ["a", "b"].map(id => liveWriteTarget(id, "block"));
    vi.spyOn(backend(), "pageOpen").mockImplementation(async (_session, id) => {
      const draft = mailPage(999, { ...file, blocks: [block("a", "a"), block("b", "b, typed before the crash")] });
      queueMicrotask(() => host.deliver({ key: "pages/P.md", page: draft, answer: { id, version: 999, took: false, outcome: { kind: "applied" } } }));
      return { key: "pages/P.md", path: "pages/P.md", baselineEntry: true };
    });
    startEditing("a", 0);
    await vi.waitFor(() => expect(shown()).toEqual(["a", "b, typed before the crash"]));
    endEdit("blur");
    expect(late.map(target => target())).toEqual(["a", null]);
    expect(liveWriteTarget("b", "block")()).toBe("b");
  });
});

describe("each selected block counts from the moment it was chosen", () => {
  it.each([
    ["b was rewritten before it was chosen", "- a\n- b2\n- c\n", null, ["c"]],
    ["a was rewritten before b was chosen", "- a2\n- b\n- c\n", null, ["a2", "b", "c"]],
    ["b was rewritten before it was chosen and again after", "- a\n- b2\n- c\n", "- a\n- b3\n- c\n", ["a", "b3", "c"]],
    ["a was rewritten after b was chosen", "- a\n- b2\n- c\n", "- a3\n- b2\n- c\n", ["a3", "b2", "c"]],
  ])("%s: Delete", async (_, before, after, left) => {
    await open("- a\n- b\n- c\n");
    selectBlock(key("a"));
    outside(before);
    moveSelection(1, true);
    if (after) outside(after);
    deleteSelection();
    expect(shown()).toEqual(left);
    expect(told()).toBe(left.length === 3);
  });
});

describe("a command on chosen blocks changes the blocks that were shown when they were chosen", () => {
  const by = "\n  tine.author:: them";
  const text = ({ b = "b", kid = "kid", more = "" }) => `- z\n- a${by}\n\t- ${kid}\n\t\t- g\n${more}- ${b}${by}\n- c\n`;
  const at = (first: string) => Object.values(doc.byId).find(node => node.raw.split("\n")[0] === first)!.id;
  const chosen = async () => { await open(text({})); selectBlock(at("a")); extendSelectionTo(at("b")); };
  /** These write into every chosen block, those below too. */
  const writers: [string, () => unknown][] = [
    ["Merge", () => mergeSelectedBlocks()], ["Heading", () => setSelectionHeading(at("c"), 2)], ["Remove author", () => removeAuthor()],
    ["the task key", () => cycleSelectionTasks()], ["Copy block refs", () => copyTargetBlockRefs()], ["Delete", () => deleteSelection()],
    ["Collapse children", () => setTargetChildrenCollapsed(true)], ["Set depth", () => runSetDepth(0)]];
  /** These act on the chosen blocks as wholes. */
  const movers: [string, () => unknown][] = [
    ["Indent", () => indentSelection()], ["Outdent", () => outdentSelection()], ["Move up", () => moveSelectionItems(-1)],
    ["Duplicate", () => duplicateTargetBlocks()], ["Insert child", () => insertChildIntoTarget()]];
  const all = () => JSON.stringify([doc.byId, loadedPage("P")!.roots]);
  const refuses = async (run: () => unknown) => {
    const before = shown();
    await run();
    expect(shown()).toEqual(before);
    expect(messages()).toEqual([t("document-block-changed")]);
    expect(topSelected()).toEqual([]);
  };
  it.each([...writers, ...movers])("%s: one of them was rewritten elsewhere", async (_, run) => {
    await chosen();
    outside(text({ b: "b phone" }));
    await refuses(run);
  });
  it.each(writers)("%s: a block below one was rewritten, or one came there", async (_, run) => {
    for (const change of [{ kid: "kid phone" }, { more: "\t- theirs\n" }]) {
      resetStore(); setToasts([]); await chosen();
      outside(text(change));
      await refuses(run);
    }
  });
  it.each([...writers, ...movers].filter(([name]) => name !== "Outdent"))("%s: a line came elsewhere, another page was opened, the user added a child and typed: it acts", async (name, run) => {
    await chosen();
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids => ids.map(() => null));
    outside(`${text({})}- synced\n`); otherPage();
    insertEmptyChildBlock(at("a"), 0); setRaw(at("b"), `b typed${by}`);
    const before = all();
    await run();
    if (name !== "Copy block refs") expect(all()).not.toBe(before);
    expect(told()).toBe(false);
  });
  it.each(movers.filter(([name]) => name !== "Outdent"))("%s: only a block below one was rewritten: it acts", async (_, run) => {
    await chosen();
    outside(text({ kid: "kid phone" }));
    const before = all();
    await run();
    expect(all()).not.toBe(before);
    expect(told()).toBe(false);
  });

  const folds = ["context-menu-ui-collapse-all", "context-menu-ui-expand-all"] as const;
  const menu = async (several: boolean, fold: typeof folds[number], between: () => void) => {
    await open(text({}).replace("- g\n", "- g\n\t\t  collapsed:: true\n\t\t\t- h\n"));
    if (several) { selectBlock(at("a")); extendSelectionTo(at("b")); }
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(1, 1, at("a"));
    between();
    const before = shown();
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === t(fold))!.click();
    dispose();
    return before;
  };
  const click = (label: string) => { [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === label)!.click(); };
  it.each([["Numbered list", () => t("context-menu-ui-numbered-list")], ["Remove author", () => t("comment-remove-author")],
    ["Copy block refs", () => t("context-menu-ui-copy-block-refs")], ...folds.map(fold => [fold, () => t(fold)] as const)] as const)("%s in a menu opened after one of several was rewritten", async (_, label) => {
    await chosen();
    outside(text({ b: "b phone" }));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(1, 1, at("a"));
    await refuses(() => click(label()));
    dispose();
  });
  it("Collapse all comments in the menu: a thread was rewritten, or one came; and with a line elsewhere it folds", async () => {
    const thread = (said: string) => `\t- \n\t  tine.quote:: a\n\t\t- ${said}\n`, page = (threads: string) => `- a\n${threads}- c\n`;
    for (const [to, acts] of [[page(thread("said").replace("quote:: a", "quote:: b")), false], [page(thread("said") + thread("theirs")), false], [`${page(thread("said"))}- synced\n`, true]] as const) {
      resetStore(); setToasts([]); await open(page(thread("said")));
      const dispose = mount(() => <ContextMenu />);
      openContextMenu(1, 1, at("a"));
      outside(to);
      const before = shown();
      click(t("comment-collapse-all"));
      expect([JSON.stringify(shown()) !== JSON.stringify(before), told()]).toEqual([acts, !acts]);
      dispose();
    }
  });
  it.each([
    ["rewritten before the drag", { b: "b phone" }, {}, false], ["rewritten during the drag", {}, { b: "b phone" }, false],
    ["with a line come elsewhere", { more: "" }, {}, true]] as const)("a drag of several, one %s", async (_, before, during, acts) => {
    await chosen();
    outside(text(before));
    const row = document.body.appendChild(document.createElement("div"));
    row.className = "ls-block"; row.dataset.blockId = at("c"); row.innerHTML = `<div class="block-main"></div>`;
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => row });
    const mouse = (type: string, y: number) => new MouseEvent(type, { bubbles: true, clientX: 0, clientY: y });
    row.addEventListener("mousedown", e => beginDrag(at("a"), e), { once: true });
    row.dispatchEvent(mouse("mousedown", 0)); document.dispatchEvent(mouse("mousemove", 20));
    outside(text({ ...before, ...during }));
    const was = shown();
    document.dispatchEvent(mouse("mouseup", 20)); await new Promise(done => setTimeout(done, 5));
    expect([JSON.stringify(shown()) !== JSON.stringify(was), told()]).toEqual([acts, !acts]);
  });
  const wholes = folds.flatMap(fold => [false, true].map(several => [fold, several] as const));
  it.each(wholes)("%s in the menu, several blocks %s: a child was rewritten, or one came", async (fold, several) => {
    for (const change of [{ kid: "kid phone" }, { more: "\t- theirs\n\t\t- h2\n" }]) {
      resetStore(); setToasts([]);
      const before = await menu(several, fold, () => outside(text(change).replace("- g\n", "- g\n\t\t  collapsed:: true\n\t\t\t- h\n")));
      expect(shown()).toEqual(before);
      expect(messages()).toEqual([t("document-block-changed")]);
    }
  });
  it.each(wholes)("%s in the menu, several blocks %s: after another page came and the user's own edit it acts", async (fold, several) => {
    const before = await menu(several, fold, () => { otherPage(); insertEmptyChildBlock(at("kid"), 0); });
    expect(shown()).not.toEqual(before);
    expect(told()).toBe(false);
  });
});

describe("a selection a newcomer ended, extended again", () => {
  const id = "\n  id:: 66666666-6666-4666-8666-666666666666";
  const attempt = async (b: string) => {
    await open(`- a\n- b${id}\n- c\n`);
    selectBlock(key("a")); moveSelection(1, true);
    outside(`- a\n- x\n- ${b}${id}\n- c\n`);
    expect(topSelected()).toEqual([]);
    moveSelection(1, true);
    expect(topSelected().length).toBeGreaterThan(1);
    deleteSelection();
    return shown().map(line => line.split("\n")[0]);
  };
  it("a chosen block was rewritten: nothing goes", async () => {
    expect(await attempt("b2")).toEqual(["a", "x", "b2", "c"]);
    expect(told()).toBe(true);
  });
  it("all that was chosen stands: what is shown now goes", async () => {
    expect((await attempt("b")).length).toBeLessThan(4);
    expect(told()).toBe(false);
  });
});

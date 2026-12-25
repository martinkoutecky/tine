// "Collapse all" and "Expand all" of a query's list write to the blocks the list showed at the click, and to no block another
// program added since. The answers are as the host gives them: the matches, with no block under them.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { answerRead, insertEmptyChildBlock, loadRoutedPage, loadedPage, resetStore, setRaw, undo } from "../document";
import { corePage, type CorePage } from "../document/coreKeys.test.support";
import { doc } from "../document/model";
import { forgetPage, reloadPage } from "../document/workingSet";
import { t } from "../i18n";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import type { BlockDto, PageRead, RefGroup } from "../types";
import { collapseQueryResults } from "./QueryCollapse";

beforeAll(initParser);
let core: CorePage | undefined;
afterEach(() => { vi.restoreAllMocks(); resetStore(); setToasts([]); core?.graph.free(); core = undefined; });

const path = (name: string) => `pages/${name}.md`;
const read = (name: string): PageRead => JSON.parse(core!.graph.get_page_by_path_json(path(name))).page;
const write = (name: string, text: string) => core!.graph.replace_files([path(name)], [new Uint8Array(new TextEncoder().encode(text))]);
const load = (name: string) => loadRoutedPage(read(name) as never);
const flat = (blocks: BlockDto[]): BlockDto[] => blocks.flatMap(block => [block, ...flat(block.children)]);
const first = (raw: string) => raw.split("\n")[0];
/** The answer for the blocks that begin with these texts, one group each. */
const answer = (...matches: [page: string, ...texts: string[]][]): Promise<RefGroup[]> => answerRead(async () => matches.map(([page, ...texts]) => ({
  page, kind: "page" as const, path: path(page),
  blocks: texts.map(text => ({ ...flat(read(page).blocks).find(block => first(block.raw) === text)!, children: [] })),
})));
/** The blocks of a page in memory that have children, with their fold. */
const folds = (name = "P") => {
  const found: Record<string, boolean> = {};
  const visit = (id: string) => { const at = doc.byId[id]; if (at.children.length) found[first(at.raw)] = at.collapsed; at.children.forEach(visit); };
  loadedPage(name)!.roots.forEach(visit);
  return found;
};
const messages = () => toasts().map(toast => toast.message);
/** A fold as the text of a block has it. */
const fold = (folded: boolean, indent: string) => folded ? `\n${indent}  collapsed:: true` : "";
const outline = (folded: boolean, { kid = "k", more = "" } = {}) =>
  `- m${fold(folded, "")}\n\t- ${kid}${fold(folded, "\t")}\n\t\t- g${fold(folded, "\t\t")}\n\t\t\t- h\n${more}`;
const branch = (folded: boolean) => `\t- theirs${fold(folded, "\t")}\n\t\t- t\n`;
const open = async (text: string) => { core = await corePage(path("P"), text, { [path("Q")]: "- q\n\t- r\n" }); };
/** The reads of the command; `during` runs while the page Q is read. */
const reads = (during = () => {}) => vi.spyOn(backend(), "getPageByPath").mockImplementation(async at => {
  if (at === path("Q")) during();
  return read(at === path("Q") ? "Q" : "P") as never;
});

describe.each([["Collapse all", true], ["Expand all", false]] as const)("%s", (_, collapsed) => {
  const before = !collapsed, theirs = branch(before);
  it.each([
    ["the page in memory at the click takes it", () => reloadPage(read("P") as never)],
    ["the page is let go and read again with it", () => { forgetPage("P"); load("P"); }],
  ])("a branch added under a match while the pages are read stays as it is: %s", async (_, arrive) => {
    await open(outline(before)); load("P");
    const groups = await answer(["P", "m"], ["Q", "q"]);
    reads(() => { write("P", outline(before, { more: theirs })); arrive(); });
    expect(await collapseQueryResults(groups, collapsed)).not.toBeNull();
    expect(folds()).toEqual({ m: collapsed, k: collapsed, g: collapsed, theirs: before });
    expect(messages()).toEqual([]);
  });
  it("a branch added before the page is first read stays as it is; of such a page the matches fold, all the answer has", async () => {
    await open(outline(before));
    const groups = await answer(["P", "m", "g"]);
    write("P", outline(before, { more: theirs }));
    reads();
    expect(await collapseQueryResults(groups, collapsed)).not.toBeNull();
    expect(folds()).toEqual({ m: collapsed, k: before, g: collapsed, theirs: before });
  });
  it.each([
    ["rewritten", outline(before, { kid: "k2" })],
    ["gone", `- m${fold(before, "")}\n\t- g${fold(before, "\t")}\n\t\t- h\n`],
  ])("a shown block below a match is %s meanwhile: nothing changes, and the user is told", async (_, after) => {
    await open(outline(before)); load("P");
    const groups = await answer(["P", "m"], ["Q", "q"]);
    reads(() => { write("P", after); reloadPage(read("P") as never); });
    expect(await collapseQueryResults(groups, collapsed)).toBeNull();
    expect(Object.values(folds())).not.toContain(collapsed);
    expect(folds("Q")).toEqual({ q: false });
    expect(messages()).toEqual([t("query-calm-results-changed", { count: 1 })]);
  });
  it("with no change from outside: nested matches, a page in two groups, a childless match, one step of Undo", async () => {
    const other = `- n${fold(before, "")}\n\t- o\n- alone {{query (task TODO)}}\n- not shown${fold(before, "")}\n\t- p\n`;
    await open(outline(before) + other); load("P");
    const groups = await answer(["P", "g", "m"], ["Q", "q"], ["P", "n", "alone {{query (task TODO)}}", "k"]);
    reads();
    const raws = () => Object.values(doc.byId).filter(node => node.page === "P").map(node => `${node.raw} ${node.collapsed}`).sort(), was = raws();
    const epochs = await collapseQueryResults(groups, collapsed);
    expect(folds()).toEqual({ m: collapsed, k: collapsed, g: collapsed, n: collapsed, "not shown": before });
    expect(folds("Q")).toEqual({ q: collapsed });
    expect(Object.values(doc.byId).find(node => node.raw.startsWith("alone"))!.raw).toBe("alone {{query (task TODO)}}");
    // What the list then opens or shuts.
    expect([...epochs!.keys()].map(id => doc.byId[id]).filter(at => at.page === "P").map(at => first(at.raw)).sort()).toEqual(["g", "h", "k", "m", "n", "o"]);
    undo();
    expect(raws()).toEqual(was);
    expect(messages()).toEqual([]);
  });
  it("the user's own new block under a match is shown at the click and folds too", async () => {
    await open(outline(before)); load("P");
    const groups = await answer(["P", "m"]);
    load("Q"); // the page clock moves on
    const kid = doc.byId[loadedPage("P")!.roots[0]].children[0], own = insertEmptyChildBlock(kid, 0)!;
    setRaw(own, "own"); insertEmptyChildBlock(own, 0);
    expect(await collapseQueryResults(groups, true)).not.toBeNull();
    expect(folds()).toEqual({ m: true, k: true, g: true, own: true });
  });
});

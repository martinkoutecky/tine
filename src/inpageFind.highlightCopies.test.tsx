import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createSignal, For, Show } from "solid-js";
import { loadSingle } from "./document/workingSet";
import { resetStore } from "./document";
import { doc, setDoc } from "./document/model";
import { closeInPageFind, inPageFindActiveIndex, inPageFindMatches, openInPageFind, paintInPageFindNow, setInPageFindQuery, stepInPageFind } from "./inpageFind";
import { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } from "./inpageReplace";
import { focusPane, paneRouter, resetPaneLayoutToSingle, splitPane } from "./navigation/panes";
import { fromRow } from "./names";
import { AstBody } from "./render/body";
import { renderedBlockTextCallCountForTests as builds } from "./render/renderedText";
import { Block } from "./render/BlockView";
import { facetsOf } from "./text/facets";
import { blk, installBlockEditorLifecycle, mount, page } from "./tests/blockEditorTestkit";

// The outline draws the first line of a PDF highlight; a table, a reference and an embed's row draw them all. One pane
// may draw one highlight at several places: Find counts each line once, from the place that shows the most.
installBlockEditorLifecycle();
const frame = () => new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
const settled = async () => { for (let i = 0; i < 4; i++) await frame(); };
const raw = "cat one\ncat two fish\nls-type:: annotation\nhl-page:: 3";
beforeEach(() => {
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Notes", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
});
afterEach(() => { setInPageFindQuery(""); closeInPageFind({ restoreFocus: false }); resetStore(); vi.restoreAllMocks(); });

const places = {
  outline: () => <Block id="a" />,
  table: () => <div class="table"><div class="sheet-cell sheet-title-cell" data-block-id="a"><div class="sheet-cell-body"><div class="sheet-title-body"><AstBody raw={doc.byId.a.raw} format="md" /></div></div></div></div>,
  reference: () => <div class="ls-block ref-block" data-block-id="a"><div class="block-content"><AstBody raw={doc.byId.a.raw} format="md" /></div></div>,
};
type Place = keyof typeof places;
/** Page Notes with the highlight in its outline (`own`), or in an embedded page only. */
function load(own: boolean) {
  resetStore();
  const note = { ...blk("a", raw), properties: facetsOf(raw, "md").properties };
  if (own) return loadSingle(page("Notes", [blk("top", "first cat"), note, blk("end", "last cat")]));
  setDoc({ loaded: true, feed: [], pages: [["Notes", "host"], ["Source", "a"]].map(([name, root]) =>
    ({ name, kind: "page" as const, title: name, preBlock: null, roots: [root], format: "md" as const, readOnly: false, guide: false, ...pageNow() })), byId: {
    host: { id: "host", raw: "{{embed [[Source]]}}", collapsed: false, parent: null, page: "Notes", children: [], ...blockNow() },
    a: { id: "a", raw, collapsed: false, parent: null, page: "Source", children: [], ...blockNow() } } });
}
async function find(word: string) { openInPageFind(); setInPageFindQuery(word); await settled(); }
const ids = () => inPageFindMatches().map(match => match.blockId);

const cases: [own: boolean, drawn: Place[]][] = [
  [true, ["outline", "table"]], [true, ["table", "outline"]], [true, ["outline", "reference"]],
  [false, ["outline", "table"]], [false, ["table", "outline"]], [false, ["reference", "table"]],
];
it.each(cases)("outline of the page: %s, drawn in %j: each line counts once, is marked and replaced where it is drawn", async (own, drawn) => {
  load(own);
  const { root, dispose } = mount(() => <main data-pane-id="main"><For each={drawn}>{place => places[place]()}</For></main>);
  try {
    await find("cat");
    expect(ids()).toEqual(own ? ["top", "a", "a", "end"] : ["a", "a"]);
    await find("fish");
    expect(ids()).toEqual(["a"]);
    expect(paintInPageFindNow().drawn).toBe(true);
    expect(root.querySelector(".inpage-find-active-block")!.matches(".sheet-title-cell,.ref-block")).toBe(true);
    expect(replaceActiveInPageFindMatch("bird")).toMatchObject({ replaced: 1 });
    expect(doc.byId.a.raw).toBe(raw.replace("fish", "bird"));
    await find("cat");
    replaceAllInPageFindMatches("X");
    expect(doc.byId.a.raw).toBe(raw.replace("fish", "bird").replace(/cat/g, "X"));
  } finally { dispose(); }
});

it("the outline keeps the mark on the line it draws, in one place as in two", async () => {
  load(true);
  const { root, dispose } = mount(() => <main data-pane-id="main"><Block id="a" />{places.table()}</main>);
  const marked = () => [...document.querySelectorAll(".inpage-find-overlay")];
  try {
    Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value(this: Range) {
      const at = this.startContainer.parentElement!;
      return [{ left: at.closest(".table") ? 100 : 1, top: 1, width: 5, height: 5 }];
    } });
    await find("one");
    paintInPageFindNow();
    expect(root.querySelector(".hl-text")?.textContent).toBe("cat one");
    expect(new Set(marked().map(el => (el as HTMLElement).style.left))).toEqual(new Set(["1px", "100px"]));
  } finally { dispose(); }
});

it("the table folds away while Find is open: its extra lines go, and Replace All leaves them at once", async () => {
  load(true);
  const [open, setOpen] = createSignal(true);
  const { dispose } = mount(() => <main data-pane-id="main"><Block id="a" /><Show when={open()}>{places.table()}</Show></main>);
  try {
    await find("cat");
    expect(ids()).toEqual(["top", "a", "a", "end"]);
    stepInPageFind(1); stepInPageFind(1);
    expect(inPageFindActiveIndex()).toBe(2);
    await settled();
    setOpen(false);
    expect(replaceActiveInPageFindMatch("X")).toMatchObject({ replaced: 0 });
    replaceAllInPageFindMatches("X");
    expect(doc.byId.a.raw).not.toContain("X two");
    await settled();
    await find("two");
    expect(ids()).toEqual([]);
  } finally { dispose(); }
});

it.each(["table", "reference"] as const)("a %s in one pane shows every line of a highlight whose outline is in another", async place => {
  load(true);
  const other = splitPane("main")!;
  paneRouter(other).openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }));
  const { root, dispose } = mount(() => <><main data-pane-id="main"><Block id="a" /></main><main data-pane-id={other}>{places[place]()}</main></>);
  const at = () => inPageFindMatches().filter(match => match.blockId === "a").map(match => match.scopeId);
  try {
    focusPane(other);
    await find("fish");
    expect(at()).toEqual([other]);
    expect(paintInPageFindNow().drawn).toBe(true);
    expect(root.querySelector(".inpage-find-active-block")!.closest("[data-pane-id]")!.getAttribute("data-pane-id")).toBe(other);
    await find("cat");
    expect(at()).toEqual(["main", other, other]);
    replaceAllInPageFindMatches("X");
    expect(doc.byId.a.raw).toBe(raw.replace(/cat/g, "X"));
  } finally { dispose(); }
});

it("a second place that draws a block builds its text once more only for a highlight", async () => {
  resetStore();
  const many = Array.from({ length: 300 }, (_, i) => blk(`n${i}`, `cat ${i}`));
  loadSingle(page("Notes", [...many, { ...blk("a", raw), properties: facetsOf(raw, "md").properties }]));
  const { dispose } = mount(() => <main data-pane-id="main">{places.reference()}<For each={many}>{({ id }) =>
    <div class="ls-block ref-block" data-block-id={id}><div class="block-content">{doc.byId[id].raw}</div></div>}</For></main>);
  try {
    const before = builds();
    openInPageFind(); setInPageFindQuery("ca");
    expect(inPageFindMatches()).toHaveLength(302);
    const first = builds();
    expect(first - before).toBeLessThanOrEqual(301 + 2);
    setInPageFindQuery("cat");
    expect(inPageFindMatches()).toHaveLength(302);
    expect(builds() - first).toBeLessThanOrEqual(2);
  } finally { dispose(); }
});

// A cell selected in an embed keeps its commands exactly while the text that shows that embed stays and the embed is drawn (UI-SHEET-EMBED).
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PaneTree } from "../App";
import { RightSidebar } from "../shell/RightSidebar";
import { applySidebarSession, setAllRightSidebarItemsCollapsed } from "../ui";
import { layoutRoot, resetPaneLayoutToSingle } from "../navigation/panes";
import { mainPaneRouter as main } from "../navigation/router";
import { maybeEditorIn } from "../tests/editorDriver";
import { installKeybindings } from "../actions/keybindings";
import { backend } from "../interface/backend";
import { setGraphMeta } from "../graphSession";
import { setCellSel } from "../sheet/selection";
import { cellSel, clearSelection } from "../actions";
import { applyGraphChange, setRaw, setPageProperty, readPageProperty, node, undo, resetStore, endEdit } from "../document";

const alpha = "{{embed [[Alpha]]}}", beta = "{{embed [[Beta]]}}", gamma = "{{embed [[Gamma]]}}";
const alphaBlock = "{{embed ((alpha))}}", betaBlock = "{{embed ((beta))}}", macro = "{{mycold}}", other = "{{mybeta}}";
type Case = { label: string; before: string; after: string; keep: boolean };
const cases: Case[] = ([
  ["pages", `${alpha} and ${beta}`, beta, false],
  ["other", `${alpha} and ${beta}`, alpha, true],
  ["blocks", `${alphaBlock} and ${betaBlock}`, betaBlock, false],
  ["blockOther", `${alphaBlock} and ${betaBlock}`, alphaBlock, true],
  ["mixed", `${alphaBlock} and ${beta} or ${gamma}`, `${beta} or ${gamma}`, false],
  ["mixedOther", `${alpha} and ${betaBlock} or ${gamma}`, `${alpha} and ${betaBlock}`, true],
  ["switch", `${beta} and ${alpha}`, beta, false],
  ["second", `${beta} and ${alpha}`, alpha, true],
  ["equal", `${alpha} and ${alpha}`, alpha, true],
  ["equalGone", `${alpha} and ${alpha}`, "text", false],
  ["nested", `{{embed [[Middle]]}} ${gamma}`, gamma, false],
  ["inner", `${alpha} and ${beta}`, beta, false],
  ["viaMacro", `${alpha} and ${beta}`, beta, false],
  ["retarget", alpha, beta, false],
  ["spelling", `{{embed   [[Alpha]]}} and ${alpha}`, alpha, false],
  ["space", "é {{embed   [[Alpha]]}}", "new {{embed   [[Alpha]]}}", true],
  ["macro", `Note ${macro}`, `New ${macro}`, true],
  ["twoMacros", `${macro} and ${other}`, other, false],
  ["twoMacrosOther", `${macro} and ${other}`, macro, true],
  ["colour", `${macro}\nbackground-color:: red`, `${macro}\nbackground-color:: yellow`, true],
  ["property", `Note\nexample:: ${alpha}`, `New\nexample:: ${alpha}`, true],
  ["propGone", `Note\nexample:: ${alpha}`, "Note", false],
  ["twoProp", `Note\nexample:: ${alpha} and ${beta}`, `Note\nexample:: ${beta}`, false],
  ["twoPropOther", `Note\nexample:: ${alpha} and ${beta}`, `Note\nexample:: ${alpha}`, true],
  ["macroProp", `Note\nexample:: ${macro}`, `New\nexample:: ${macro}`, true],
  ["macroPropGone", `Note\nexample:: ${macro}`, "New", false],
  ["header", alpha, "", false],
  ["headerMacro", macro, "", false],
  ["headerBeside", `Old ${alpha}`, `New ${alpha}`, true],
  ["headerTwo", `${alpha} and ${beta}`, beta, false],
  ["headerTwoOther", `${alpha} and ${beta}`, alpha, true],
] as const).map(([label, before, after, keep]) => ({ label, before, after, keep }));

const block = (id: string, raw: string, children: unknown[] = []) => ({ id, raw, children, collapsed: false });
const grid = (id: string) => ({
  ...block(id, "Grid\ntine.view:: grid", [block(`row${id}`, "", [block(`cell${id}`, "F")])]),
  properties: [["tine.view", "grid"] as [string, string]],
});
/** The grid of page `name`; its key is in small letters, as every key is. */
const gridOf = (name: string) => grid(name.toLowerCase());
const pageOf = (name: string, blocks: unknown[], pre_block: string | null = null) =>
  ({ id: `pages/${name}.md`, name, title: name, kind: "page" as const, pre_block, blocks });
const tick = async () => { for (let i = 0; i < 50; i++) await Promise.resolve(); };
const cellIn = (root: HTMLElement, id = "alpha") => root.querySelector<HTMLElement>(`.sheet-cell[data-block-id="cell${id}"]`);
const press = () => !document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
const selectCell = (root: HTMLElement, id = "alpha") =>
  setCellSel({ gridId: id, surfaceId: cellIn(root, id)!.dataset.sheetSurfaceId!, row: 0, col: 0 });
const changed = (name: string) => applyGraphChange({ path: `pages/${name}.md`, name, kind: "page", created: false, removed: false });

const releases: (() => void)[] = [];
afterEach(() => {
  releases.splice(0).forEach(release => release());
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  setGraphMeta(null);
  endEdit("blur"); setCellSel(null); clearSelection(); resetStore();
  resetPaneLayoutToSingle(); main.resetTabsToJournals();
  vi.restoreAllMocks();
});
function open(page: (name: string) => ReturnType<typeof pageOf>, card: boolean): HTMLElement {
  vi.spyOn(backend(), "getPage").mockImplementation(async name => page(name) as never);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => page(path.slice(6, -3)) as never);
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
    ids.map(id => ({ page: id, kind: "page" as const, path: `pages/${id}.md`, blocks: [grid(id)] })) as never);
  setGraphMeta({ macros: { mycold: alpha, mybeta: beta, middle: "{{embed [[Middle]]}}" } } as never);
  releases.push(installKeybindings());
  main.replaceActiveRoute({ kind: "page", name: card ? "Other" : "Host", pageKind: "page" });
  if (card) applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Host", pageKind: "page" }] });
  const root = document.createElement("div");
  document.body.append(root);
  releases.push(render(() => <><PaneTree node={layoutRoot()} path={[]} /><RightSidebar /></>, root), () => root.remove());
  return root;
}

const modes = ["outside", "undo", "foldOutside", "foldUndo", "card", "close"];
const runs = cases.flatMap(entry => modes
  .filter(mode => entry.label.startsWith("header") ? ["outside", "undo"].includes(mode) : mode !== "close" || entry.label === "pages")
  .map(mode => ({ ...entry, mode })));
it.each(runs)("$label $mode", async ({ label, before, after, keep, mode }) => {
  const header = label.startsWith("header"), inner = label === "inner" || label === "viaMacro";
  const folded = mode.startsWith("fold"), back = mode.toLowerCase().includes("undo");
  const id = inner ? "inner" : "host";
  let raw = back ? after : before;
  const root = open(name => name === "Host"
    ? pageOf(name, [block("host", header ? "Body" : label === "viaMacro" ? "{{middle}}" : inner ? "{{embed [[Middle]]}}" : raw)], header && raw ? `example:: ${raw}` : null)
    : name === "Middle" ? pageOf(name, [block("inner", inner ? raw : `${alpha} and ${beta}`)])
    : name === "Other" ? pageOf(name, [block("empty", "Other")]) : pageOf(name, [gridOf(name)]), folded || mode === "card" || mode === "close");
  const current = () => header ? readPageProperty("Host", "example") ?? "" : node(id)?.raw;
  await tick();
  if (back) {
    if (label === "retarget") await vi.waitFor(() => expect(cellIn(root, "beta")).toBeTruthy());
    await vi.waitFor(() => expect(current()).toBe(after));
    if (header) setPageProperty("Host", "example", before); else setRaw(id, before);
  }
  await tick();
  await vi.waitFor(() => expect(cellIn(root), root.textContent ?? "").toBeTruthy());
  if (label === "switch") selectCell(root, "beta");
  selectCell(root);
  expect(cellSel()?.gridId).toBe("alpha");
  if (folded) { setAllRightSidebarItemsCollapsed(true); expect(cellIn(root)).toBeNull(); }
  if (mode === "close") root.querySelector<HTMLButtonElement>(".rs-close")!.click();
  else {
    if (back) expect(undo()).toBe(true);
    else { raw = after; await changed(inner ? "Middle" : "Host"); }
    await tick();
    await vi.waitFor(() => expect(current()).toBe(after));
  }
  await tick();
  const shown = mode !== "foldOutside" && (keep || label === "spelling");
  const cell = cellIn(root);
  expect({ shown: !!cell, highlight: !!cell?.classList.contains("sheet-cell-selected"), active: !!cellSel() })
    .toEqual({ shown, highlight: shown && keep, active: keep });
  // A collapsed card draws no cell, so no key acts on it.
  const acts = keep && shown;
  expect(press()).toBe(acts);
  await tick();
  expect(node("cellalpha")?.raw).toBe(acts ? "" : "F");
  if (node("cellbeta")) expect(node("cellbeta").raw).toBe("F");
});

it("selecting a cell encodes none of its host's text", async () => {
  const raw = alpha + "x".repeat(100_000);
  const root = open(name => pageOf(name, [name === "Host" ? block("host", raw) : grid(name)]), false);
  await vi.waitFor(() => expect(cellIn(root)).toBeTruthy());
  const encode = vi.spyOn(TextEncoder.prototype, "encode");
  selectCell(root);
  expect(encode.mock.calls.filter(([text]) => text === raw)).toEqual([]);
});

it.each([
  ["another block changes", [["0", "changed"], ["1", alpha]], true],
  ["a line arrives above the embed", [["0", "first"], ["1", "beside"], ["2", alpha]], false],
] as const)("a cell selected in an embed, then %s in the host page, then Delete", async (_what, after, keep) => {
  let blocks: readonly (readonly [string, string])[] = [["0", "beside"], ["1", alpha]];
  const root = open(name => pageOf(name, name === "Host" ? blocks.map(([id, raw]) => block(id, raw)) : [gridOf(name)]), false);
  await vi.waitFor(() => expect(cellIn(root)).toBeTruthy());
  selectCell(root);
  blocks = after;
  await changed("Host");
  await vi.waitFor(() => expect(node("0")?.raw).toBe(after[0][1]));
  await tick();
  expect(!!cellSel()).toBe(keep);
  press();
  await tick();
  expect(node("cellalpha").raw).toBe(keep ? "" : "F");
  expect(after.map(([id]) => node(id).raw)).toEqual(after.map(([, raw]) => raw));
});

const hosts = {
  header: { host: block("host", "Body"), pre: `example:: ${alpha}` },
  page: { host: block("host", alpha), pre: null },
  block: { host: block("host", alphaBlock), pre: null },
  property: { host: block("host", `Note\nexample:: ${alpha}`), pre: null },
  nested: { host: block("host", "{{embed [[Middle]]}}"), pre: null },
};
const at = (row: number, col: number) => ({ row, col });
const typed = {
  cell: [{ row: 0, col: 0 }, [["x", "G"], ["H"]]],
  range: [{ kind: "range", anchor: at(1, 0), focus: at(0, 1) }, [["F", "x"], ["H"]]],
  empty: [{ row: 1, col: 1 }, [["F", "G"], ["H", "x"]]],
  row: [{ kind: "row-seam", anchor: at(0, 0), col: 0, at: 1 }, [["F", "G"], ["x"], ["H"]]],
  column: [{ kind: "col-seam", anchor: at(0, 0), row: 0, at: 1 }, [["F", "x", "G"], ["H", ""]]],
} as const;
it.each(Object.keys(hosts).flatMap(where => Object.keys(typed).map(what => [where, what] as const)))(
  "the first character typed over a grid in a %s embed arrives (%s)", async (where, what) => {
    // jsdom resolves inherited styles in time exponential in the depth of the page.
    vi.spyOn(window, "getComputedStyle").mockImplementation(el => (el as HTMLElement).style);
    const { host, pre } = hosts[where as keyof typeof hosts], [sel, want] = typed[what as keyof typeof typed];
    const rows = [["F", "G"], ["H"]].map((cells, row) => block(`row${row}`, "", cells.map((raw, col) => block(`c${row}${col}`, raw))));
    const sheet = { ...grid("alpha"), children: rows };
    const root = open(name => name === "Host" ? pageOf(name, [host], pre)
      : pageOf(name, name === "Middle" ? [block("inner", alpha)] : [sheet]), false);
    vi.mocked(backend().resolveBlocks).mockImplementation(async ids =>
      ids.map(id => ({ page: id, kind: "page" as const, path: `pages/${id}.md`, blocks: [sheet] })) as never);
    const first = () => root.querySelector<HTMLElement>('.sheet-cell[data-block-id="c00"]');
    await vi.waitFor(() => expect(first(), root.textContent ?? "").toBeTruthy());
    setCellSel({ gridId: "alpha", surfaceId: first()!.dataset.sheetSurfaceId!, ...sel } as never);
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "x", bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(maybeEditorIn(root)?.value()).toBe("x"));
    endEdit("blur");
    expect(node("alpha").children.map(row => node(row).children.map(id => node(id).raw))).toEqual(want);
  });

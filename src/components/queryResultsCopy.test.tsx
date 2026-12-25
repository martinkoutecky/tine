import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { closeExportModal, exportModal } from "../ui";
import { openQueryResultsCopy, openReferenceResultsCopy } from "../query/queryResultsCopy";
import { bumpGraphEpoch } from "../graphSession";
import type { BlockDto, RefGroup } from "../types";
import { ResultsTicket } from "../document/queryResultsEpoch";
import { initParser } from "../text/parse";
import { beginPageHeaderEdit, exportNodesFor, ensurePageLoaded, resetStore } from "../document";

beforeAll(initParser);

const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, children, collapsed: false });
afterEach(() => { vi.restoreAllMocks(); closeExportModal(); resetStore(); });

it.each(["md", "org"] as const)("copies the %s preamble itself before and after source hydration", async format => {
  const source = { id: `pages/Copy.${format}`, name: "Copy", title: "Copy", kind: "page" as const, format,
    pre_block: (format === "md" ? "related:: [[Target]]" : "#+RELATED: [[Target]]") + "\n\nProse [[Target]]\n",
    blocks: [block("ordinary", "Unrelated outline")] };
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(source);
  for (const loaded of [false, true]) {
    if (loaded) ensurePageLoaded(source);
    const groups: RefGroup[] = [{ page: "Copy", kind: "page", path: source.id,
      blocks: [{ ...block("page-preamble:Page:copy", "Prose [[Target]]"), page_preamble: true }], ...readNow() }];
    ResultsTicket.capture().adopt(groups);
    await openQueryResultsCopy(groups);
    const modal = exportModal();
    expect(modal && "nodes" in modal && modal.nodes).toMatchObject([{ raw: "Copy", children: [{ raw: "Prose [[Target]]", children: [] }] }]);
    expect(JSON.stringify(modal)).not.toContain("Unrelated outline");
    closeExportModal();
  }
});

it("copies duplicate matched descendants only once under the journal date title", async () => {
  const child = block("c", "Child");
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue({ id: "journals/2026_10_13.md", name: "Oct 13th, 2026", title: "Oct 13th, 2026", kind: "journal", pre_block: null,
    blocks: [block("p", "Parent", [child])] });
  const groups: RefGroup[] = [{ page: "Oct 13th, 2026", kind: "journal", path: "journals/2026_10_13.md", blocks: [block("p", "Parent", [child]), child], ...readNow() }];
  ResultsTicket.capture().adopt(groups);
  await openQueryResultsCopy(groups);
  const modal = exportModal();
  expect(modal && "nodes" in modal && modal.nodes).toMatchObject([{ raw: "Oct 13th, 2026", format: "md", children: [
    { raw: "Parent", format: "md", children: [{ raw: "Child", format: "md", children: [] }] },
  ] }]);
});

it.each([64, 128])("reads each child list once across 50 chains of depth %s", depth => {
  let reads = 0;
  const rows: BlockDto[] = [];
  const roots: BlockDto[] = [];
  for (let chain = 0; chain < 50; chain++) {
    let children: BlockDto[] = [];
    for (let level = depth; level > 0; level--) {
      const next = children;
      const row = { ...block(`${chain}-${level}`, ""), get children() { reads++; return next; } };
      rows.push(row);
      children = [row];
    }
    roots.push(children[0]);
  }
  const deduped = exportNodesFor.roots(rows);
  expect(reads).toBe(50 * depth);
  expect(deduped.map(row => row.id)).toEqual(roots.map(row => row.id));
});

it("resolves every selected row of an unloaded page from one walk of it", async () => {
  const visits = async (count: number) => {
    let reads = 0;
    const id = (i: number) => `4e719cb2-ec4b-4ff7-9fd9-${String(i).padStart(12, "0")}`;
    const rows = Array.from({ length: count }, (_, i) => block(`b${i}`, `Row ${i}\nid:: ${id(i)}`));
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue({ id: "pages/Copy.md", name: "Copy", title: "Copy", kind: "page", pre_block: null,
      blocks: rows.map(row => ({ ...row, get children() { reads++; return []; } })) });
    const groups: RefGroup[] = [{ page: "Copy", kind: "page", path: "pages/Copy.md", blocks: rows, ...readNow() }];
    for (const copy of [() => openQueryResultsCopy(groups), () => openReferenceResultsCopy(groups, () => true)]) {
      await copy();
      const modal = exportModal();
      expect(modal && "nodes" in modal && modal.nodes[0].children).toHaveLength(count);
      closeExportModal();
    }
    return reads / count;
  };
  expect(await visits(1000)).toBe(await visits(10));
});

it("reads each source page once however its rows interleave", async () => {
  const id = (page: string, i: number) => `${page}-${i}`;
  const read = vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => {
    const name = path === "pages/A.md" ? "A" : "B";
    return { id: path, name, title: name, kind: "page", pre_block: null, blocks: Array.from({ length: 500 }, (_, i) => block(id(name, i), `${name} ${i}`)) } as never;
  });
  const groups: RefGroup[] = Array.from({ length: 1000 }, (_, i) => {
    const name = i % 2 ? "B" : "A";
    return { page: name, kind: "page", path: `pages/${name}.md`, blocks: [block(id(name, i >> 1), `${name} ${i >> 1}`)], ...readNow() };
  });
  ResultsTicket.capture().adopt(groups);
  await openQueryResultsCopy(groups);
  const modal = exportModal();
  expect(modal && "nodes" in modal && modal.nodes.map(node => node.children[0].raw)).toEqual(groups.map(group => group.blocks[0].raw));
  expect(read).toHaveBeenCalledTimes(2);
  closeExportModal(); read.mockClear();
  await openReferenceResultsCopy(groups, () => true);
  expect(read).toHaveBeenCalledTimes(2);
});

it("hydrates the selected source subtree without copying unrelated roots", async () => {
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue({ id: "pages/Copy.md", name: "Copy", title: "Copy", kind: "page", pre_block: null,
    blocks: [block("p", "Parent", [block("c", "Child")]), block("x", "Unrelated")] });
  const groups: RefGroup[] = [{ page: "Copy", kind: "page", path: "pages/Copy.md", blocks: [block("p", "Parent")], ...readNow() }];
  ResultsTicket.capture().adopt(groups);
  await openQueryResultsCopy(groups);
  const modal = exportModal();
  expect(modal && "nodes" in modal && modal.nodes[0].children[0].children[0].raw).toBe("Child");
  expect(JSON.stringify(modal)).not.toContain("Unrelated");
});

it("does not open a copy modal after switching graph during source hydration", async () => {
  let finish!: (value: null) => void;
  vi.spyOn(backend(), "getPageByPath").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const pending = openQueryResultsCopy([{ page: "Copy", kind: "page", path: "pages/Copy.md", blocks: [block("p", "Parent")], ...readNow() }]);
  bumpGraphEpoch(); finish(null); await pending;
  expect(exportModal()).toBeNull();
});

// D-20261119-PG, review da945bc19 (AR-1): a result's synthetic rows are checked
// against where the source's header ends, the one answer `pageOpening` gives,
// so later property groups and an open header editor do not turn unchanged
// rows into "results changed".
it.each([["unloaded"], ["loaded"], ["loaded, header open"]] as const)("copies the header and opening rows of a page with later property groups (%s)", async state => {
  const header = "related:: [[Target]]";
  const opening = "later:: x\nlast:: y\n\nProse [[Target]]";
  const source = { id: "pages/Groups.md", name: "Groups", title: "Groups", kind: "page" as const, format: "md" as const,
    pre_block: `${header}\n\n${opening}\n`, blocks: [block("ordinary", "Unrelated outline")] };
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(source);
  if (state !== "unloaded") ensurePageLoaded(source);
  const groups: RefGroup[] = [{ page: "Groups", kind: "page", path: source.id, blocks: [
    { ...block("page-property:Page:groups", header), page_property: true },
    { ...block("page-preamble:Page:groups", opening), page_preamble: true },
  ], ...readNow() }];
  // The user opens the source's header editor; the query's answer is adopted
  // once that settles, as a rerun adopts it.
  if (state === "loaded, header open") {
    expect(beginPageHeaderEdit("Groups")).toBeTruthy();
    await vi.waitFor(() => expect(ResultsTicket.settled()).toBe(true));
  }
  ResultsTicket.capture().adopt(groups);
  await openQueryResultsCopy(groups);
  const modal = exportModal();
  expect(modal && "nodes" in modal && modal.nodes).toMatchObject([{ raw: "Groups", children: [
    { raw: expect.stringContaining("related:: [[Target]]") }, { raw: opening, children: [] },
  ] }]);
});

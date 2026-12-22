import { afterEach, describe, expect, it, vi } from "vitest";
import { ensurePageLoaded, forgetPage, reloadPage, resetStore } from "../document/workingSet";
import { doc } from "../document/model";
import {
  buildMatrixWindow,
  clearMatrixDimensionCache,
  invalidateMatrixDimensions,
  matrixDimensionCacheSizeForTests,
  observeMatrixDimensions,
  pendingMatrixDimensionScansForTests,
} from "./matrix";

afterEach(() => {
  clearMatrixDimensionCache();
  resetStore();
  vi.useRealTimers();
});

it.each([8, 32])("GH #886: disjoint admission and forgetting never rescan K observed grids, K=%i", K => {
  vi.useFakeTimers();
  let reads = 0;
  const stops: (() => void)[] = [];
  for (let i = 0; i < K; i++) stops.push(observeMatrixDimensions(`grid${i}`, Array.from({ length: 500 }, (_, j) => `r${i}-${j}`), () => { reads++; return 3; }, () => {}));
  try {
    vi.runAllTimers(); reads = 0;
    ensurePageLoaded({ name: "unrelated", title: "unrelated", kind: "page", pre_block: null, blocks: [] });
    expect(reads).toBe(0); vi.runAllTimers(); expect(reads).toBe(0);
    forgetPage("unrelated"); vi.runAllTimers(); expect(reads).toBe(0);
  } finally { stops.forEach(stop => stop()); }
});

it("GH #886: same-ID row replacement and removal update widths only in the owning grid", () => {
  const page = (wide: boolean) => ({ name: "P", title: "P", kind: "page" as const, pre_block: null,
    blocks: [{ id: "row", raw: wide ? "wide" : "narrow", collapsed: false,
      children: wide ? [{ id: "cell", raw: "cell", collapsed: false, children: [] }] : [] }] });
  ensurePageLoaded(page(true));
  let cols = 0;
  // Width 3 -> 1 makes shrink discovery observable as well as growth.
  const stop = observeMatrixDimensions("grid", ["row"], () => pageByNameForWidth(), n => { cols = n; });
  function pageByNameForWidth() { return doc.byId.row?.children.length ? 3 : 1; }
  let unrelatedReads = 0;
  const stopOther = observeMatrixDimensions("other", ["other-row"], () => { unrelatedReads++; return 4; }, () => {});
  unrelatedReads = 0;
  try {
    expect(cols).toBe(3); reloadPage(page(false)); expect(cols).toBe(1);
    reloadPage(page(true)); expect(cols).toBe(3);
    forgetPage("P"); expect(cols).toBe(1);
    expect(unrelatedReads).toBe(0);
    // The still-observed missing row becomes available again on admission.
    ensurePageLoaded(page(true)); expect(cols).toBe(3);
    expect(unrelatedReads).toBe(0);
  } finally { stop(); stopOther(); }
});

it("evicting a page from the working set clears its rows' matrix dimensions", () => {
  ensurePageLoaded({
    name: "evicted", title: "evicted", kind: "page", pre_block: null,
    blocks: [{ id: "evict-row", raw: "row", collapsed: false, children: [{ id: "evict-cell", raw: "cell", collapsed: false, children: [] }] }],
  });
  let cols = 0;
  const stop = observeMatrixDimensions("evict-grid", ["evict-row"], () => doc.byId["evict-row"]?.children.length ? 3 : 1, n => { cols = n; });
  try {
    expect(cols).toBe(3);
    for (let i = 0; i < 85; i++) {
      ensurePageLoaded({ name: `filler-${i}`, title: `filler-${i}`, kind: "page", pre_block: null, blocks: [] });
    }
    expect(doc.byId["evict-row"]).toBeUndefined();
    expect(cols).toBe(1);
  } finally { stop(); }
});

describe("matrix window and dimensions", () => {
  it("builds a tall-grid window without copying logical row metadata", () => {
    const matrix = buildMatrixWindow([
      { id: "r50000", cellIds: ["a"] },
      { id: "r50001", cellIds: ["b", "c"] },
    ], {
      totalRows: 100_000,
      totalCols: 3,
      rowStart: 50_000,
      colStart: 0,
      visibleCols: 3,
    });
    expect(matrix.rows).toBe(100_000);
    expect(matrix.rowIds).toEqual(["r50000", "r50001"]);
    expect(matrix.cells).toHaveLength(6);
    expect(matrix.cells[0]).toMatchObject({ row: 50_000, col: 0, blockId: "a" });
    expect(matrix.cells.at(-1)).toMatchObject({ row: 50_001, col: 2, blockId: null });
  });

  it("restarts incomplete discovery after the last observer unmounts", () => {
    vi.useFakeTimers();
    const rows = Array.from({ length: 2_000 }, (_, row) => `r${row}`);
    const width = (id: string) => id === "r1999" ? 7 : 1;
    let cols = 0;
    const stop = observeMatrixDimensions("grid", rows, width, (next) => { cols = next; });
    expect(cols).toBe(1);
    stop();
    vi.runAllTimers();
    expect(matrixDimensionCacheSizeForTests()).toBe(0);

    const stopAgain = observeMatrixDimensions("grid", rows, width, (next) => { cols = next; });
    vi.runAllTimers();
    expect(cols).toBe(7);
    stopAgain();
  });

  it("publishes both shrinking and growing widths after invalidation", () => {
    vi.useFakeTimers();
    const rows = Array.from({ length: 1_200 }, (_, row) => `r${row}`);
    const widths = new Map(rows.map((id) => [id, id === "r1199" ? 5 : 1]));
    let cols = 0;
    const stop = observeMatrixDimensions("grid", rows, (id) => widths.get(id) ?? 0, (next) => { cols = next; });
    vi.runAllTimers();
    expect(cols).toBe(5);

    widths.set("r1199", 1);
    invalidateMatrixDimensions("grid");
    vi.runAllTimers();
    expect(cols).toBe(1);

    widths.set("r1199", 8);
    invalidateMatrixDimensions("grid");
    vi.runAllTimers();
    expect(cols).toBe(8);
    stop();
  });

  it("does not retain tall row arrays after their last observers leave", () => {
    vi.useFakeTimers();
    for (let grid = 0; grid < 50; grid++) {
      const rows = Array.from({ length: 10_000 }, (_, row) => `${grid}:${row}`);
      observeMatrixDimensions(`${grid}`, rows, () => 1, () => {})();
    }
    expect(matrixDimensionCacheSizeForTests()).toBe(0);
    expect(pendingMatrixDimensionScansForTests()).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("cancels discarded-entry and clear-all scan timers", () => {
    vi.useFakeTimers();
    const first = Array.from({ length: 1_000 }, (_, row) => `a${row}`);
    const second = Array.from({ length: 1_000 }, (_, row) => `b${row}`);
    const stopFirst = observeMatrixDimensions("grid", first, () => 1, () => {});
    expect(vi.getTimerCount()).toBe(1);
    observeMatrixDimensions("grid", second, () => 1, () => {});
    expect(vi.getTimerCount()).toBe(1);
    stopFirst();
    clearMatrixDimensionCache();
    expect(matrixDimensionCacheSizeForTests()).toBe(0);
    expect(pendingMatrixDimensionScansForTests()).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });
});

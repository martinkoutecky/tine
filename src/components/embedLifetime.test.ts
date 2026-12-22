import { expect, it, vi } from "vitest";
import { batch, createComputed, createRoot, createSignal, on, onCleanup } from "solid-js";
import { cellSel, ownSelectionSurface } from "../actions";
import { setCellSel } from "../sheet/selection";
import { invalidateBinding } from "../binding";
import { backend } from "../interface/backend";

it.each([1, 4, 12])("only selected sources at depth %i stay observed across retirement", depth => {
  const sources = Array.from({ length: depth }, () => createSignal(true));
  const read = vi.spyOn(backend(), "getPage"), write = vi.spyOn(backend(), "pageSubmit");
  let captures = 0, checks = 0, active = 0;
  const place = createRoot(stop => { ownSelectionSurface("place"); return stop; });
  let leaf = "place";
  const groups = createRoot(stop => {
    for (const [index, [present]] of sources.entries()) {
      const id = "embed" + index;
      ownSelectionSurface(id, undefined, leaf, {
        embed(end) {
          captures++;
          active++;
          onCleanup(() => { active--; });
          createComputed(on(present, shown => {
            checks++;
            if (!shown) end();
          }, { defer: true }));
        },
      });
      leaf = id;
    }
    return stop;
  });
  const point = { gridId: "sheet", surfaceId: leaf, row: 0, col: 0 };
  try {
    expect(captures).toBe(0);
    batch(() => { setCellSel(point); sources[0][1](false); });
    expect(cellSel()).toBeNull();
    expect([captures, checks, active]).toEqual([depth, 1, 0]);
    sources[0][1](true);
    setCellSel(point);
    setCellSel({ ...point, col: 1 });
    expect([captures, checks, active]).toEqual([2 * depth, 1, depth]);
    invalidateBinding();
    expect(active).toBe(0);
    setCellSel(point);
    groups();
    expect(cellSel()?.gridId).toBe("sheet");
    sources[depth - 1][1](false);
    expect(cellSel()).toBeNull();
    expect([captures, checks, active, read.mock.calls.length, write.mock.calls.length]).toEqual([3 * depth, 2, 0, 0, 0]);
  } finally {
    setCellSel(null);
    groups();
    place();
    vi.restoreAllMocks();
  }
});

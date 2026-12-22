import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Highlight } from "../../interface/ipc.gen";
import { replayEdits } from "./pdfHighlightState";

// What crosses the wasm bridge, counted around the real implementation.
const bridge = vi.hoisted(() => ({ calls: 0, chars: 0 }));
vi.mock("../../interface/wasm/lsdoc_wasm.js", async (original) => {
  const wasm = await original<typeof import("../../interface/wasm/lsdoc_wasm.js")>();
  return {
    ...wasm,
    replay_highlights: (json: string) => {
      bridge.calls++;
      bridge.chars += json.length;
      return wasm.replay_highlights(json);
    },
  };
});

function item(id: string, text: string): Highlight {
  const rect = { left: Math.PI, top: 2, width: 3, height: 4 };
  return { id, color: "yellow", page: 1, text, image: null, position: { page: 1, bounding: rect, rects: [rect, { ...rect, top: 4.5 }] } };
}
const onDisk = (h: Highlight): Highlight =>
  ({ ...h, text: `${h.text} on disk`, page: 2, position: { ...h.position, page: 2 } });

describe("replay transport", () => {
  beforeEach(() => { bridge.calls = bridge.chars = 0; });

  it("sends one recoloured row of 10,000 and keeps every other slot from disk", () => {
    const base = Array.from({ length: 10_000 }, (_, i) => item(String(i), "x".repeat(1800)));
    const local = base.map((h, i) => i === 5123 ? { ...h, color: "green" } : h);
    const disk = base.map(onDisk);
    const result = replayEdits(base, local, disk);
    expect(result.length).toBe(disk.length);
    expect(result.every((h, i) => h.id === disk[i].id && h.text === disk[i].text && h.color === local[i].color
      && h.page === 2 && h.position.page === 2 && h.position.bounding.left === Math.PI)).toBe(true);
    expect(bridge.calls).toBe(1);
    expect(bridge.chars).toBeLessThan(8000);
  });

  it("answers an aligned replay as the full one does, without changing its inputs", () => {
    const [a, b, c] = [item("a", "Café"), item("b", "中文"), item("c", "🤔")];
    const disk = [a, b, c].map(onDisk);
    const local = [a, { ...b, color: "red" }, { ...c, text: "local" }];
    const inputs = structuredClone([[a, b, c], local, disk]);
    const aligned = replayEdits([a, b, c], local, disk);
    // A fourth row, only on disk, breaks the alignment and takes the full path.
    const full = replayEdits([a, b, c], local, [...disk, item("d", "new")]);
    expect(full.length).toBe(4);
    expect(aligned).toEqual(full.slice(0, 3));
    expect(aligned.map((h) => [h.color, h.text, h.page])).toEqual(
      [["yellow", disk[0].text, 2], ["red", disk[1].text, 2], ["yellow", "local", 2]]);
    expect([[a, b, c], local, disk]).toEqual(inputs);
  });

  it("takes the full path when ids repeat, move or are missing", () => {
    const [a, b] = [item("a", "one"), item("b", "two")];
    const red = { ...b, color: "red" };
    expect(replayEdits([a, b], [a, red], [b, a]).map((h) => [h.id, h.color])).toEqual([["b", "red"], ["a", "yellow"]]);
    expect(replayEdits([a, b], [red], [a, b]).map((h) => [h.id, h.color])).toEqual([["b", "red"]]);
    // Repeated ids: the last local row of an id speaks for all its disk rows.
    expect(replayEdits([b, b], [b, red], [b, b]).map((h) => h.color)).toEqual(["red", "red"]);
  });
});

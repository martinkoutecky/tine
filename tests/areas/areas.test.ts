// How the splits share the window (ui/src/shell/areas.ts), by chance: whatever is opened, closed and moved, in whatever order,
// the splits fill the window, and a new one comes where it was asked for. Run by `bin/walls --test`.
import assert from "node:assert/strict";
import type { Area } from "../../ui/src/channel/index.ts";
import { type Box, drawn, type Place, withLineAt, withOne, withoutOne } from "../../ui/src/shell/areas.ts";

let seed = 1;
const below = (n: number): number => (seed = (seed * 48271) % 2147483647) % n;
const isNear = (a: number, b: number, what: string): void => assert(Math.abs(a - b) < 1e-6, `${what}: ${a}, not ${b}`);
const size = (b: Box): number => b.width * b.height;
const edges = ({ left, top, width, height }: Box) => ({ left, up: top, right: left + width, down: top + height });

function isWhole(all: readonly Area[], isOutermost = true): void {
  isNear(all.reduce((n, { share }) => n + share, 0), 1, "the shares");
  assert(isOutermost || all.length > 1, "one stands alone in an area");
  for (const { share, areas } of all) {
    assert(share > 0);
    if (areas.length) isWhole(areas, false);
  }
}

for (let run = 0; run < 3000; run++) {
  let all: Area[] = [{ share: 1, areas: [] }];
  for (let step = 0; step < 14; step++) {
    const { splits, lines } = drawn(all);
    const before = JSON.stringify(all);
    const kind = below(6);
    const side = (["left", "right", "up", "down"] as const)[below(4)]!;
    if (kind < 3 || splits.length === 1) {
      const place: Place = kind === 0 && lines.length ? { between: lines[below(lines.length)]! } : kind === 1 ? { along: side } : { beside: below(splits.length), side };
      const { areas, at } = withOne(all, place);
      const now = drawn(areas).splits;
      const made = now[at]!;
      assert.equal(now.length, splits.length + 1);
      if ("beside" in place) {
        const old = splits[place.beside]!;
        isNear(size(made), size(old) / 2, "half of the one it stands beside");
        isNear(edges(made)[side], edges(old)[side], "at its edge");
      }
      if ("along" in place) {
        isNear(edges(made)[side], side === "left" || side === "up" ? 0 : 1, "at the window's edge");
        isNear(side === "left" || side === "right" ? made.height : made.width, 1, "along all of it");
      }
      isWhole(withoutOne(areas, at).areas);
      assert.equal(JSON.stringify(all), before, "what was given is as it was");
      all = areas;
    } else if (kind < 5) {
      const gone = below(splits.length);
      const { areas, to } = withoutOne(all, gone);
      const now = drawn(areas).splits;
      assert.equal(now.length, splits.length - 1);
      assert(size(now[to]!) > size(splits[to < gone ? to : to + 1]!) - 1e-9, "the one beside it gets room");
      all = areas;
    } else if (lines.length) {
      const nth = below(lines.length);
      const line = lines[nth]!;
      const to = line.from + ((line.to - line.from) * (10 + below(80))) / 100;
      all = withLineAt(all, line, to);
      const { box, flat } = drawn(all).lines[nth]!;
      isNear(flat ? box.top : box.left, to, "the line is where it was put");
    }
    isWhole(all);
    isNear(drawn(all).splits.reduce((n, b) => n + size(b), 0), 1, "the window is full");
  }
}

// The owner of "which source bytes draw the hit Find highlights" (drawnHits.tsx), on blocks that are not drawn:
// the proof draw is the reference. Counts proof draws and query work.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { useContext } from "solid-js";
import { loadSingle } from "../document/workingSet";
import { emptyPage } from "../document/convert";
import { resetStore } from "../document";
import { backend } from "../backend";
import { renderedBlocks } from "../lazyObserve";
import { ProofDraw } from "../createNearBlockMount";
import { initParser } from "./parse";
import { drawnHitSources } from "./drawnHits";
import { Block } from "../components/Block";
import { mount } from "../tests/blockEditorTestkit";

const draws = vi.hoisted(() => ({ n: 0 }));
vi.mock("../components/Rendered", async (original) => {
  const real = await original<typeof import("../components/Rendered")>();
  return { ...real, Rendered: (props: Parameters<typeof real.Rendered>[0]) => { if (useContext(ProofDraw)) draws.n++; return real.Rendered(props); } };
});

beforeAll(async () => { await initParser(); });
afterEach(() => { resetStore(); vi.restoreAllMocks(); });

function load(raw: string, fmt: "md" | "org" = "md", id = "p0") {
  loadSingle({ ...emptyPage("Proof", "page", fmt), blocks: [{ id, raw, collapsed: false, children: [] }] });
  draws.n = 0;
  return (query: string, ordinals: number[], all = false) => drawnHitSources(id, raw, fmt, query, ordinals, true, all);
}

describe("drawnHitSources on a block that is not drawn", () => {
  it("reads the hit from the proof draw, single and all", () => {
    const hits = load("**foo** bar [x](foo) foo");
    expect(hits("foo", [0])).toEqual([{ start: 2, end: 5 }]);
    expect(hits(" foo ", [1])).toEqual([{ start: 21, end: 24 }]); // the query is trimmed, as Find paints it
    expect(hits("foo", [0, 1, 2], true)).toEqual([{ start: 2, end: 5 }, { start: 21, end: 24 }, null]);
  });

  it("a proof draw starts no query run and latches nothing", async () => {
    const parse = vi.spyOn(backend(), "parseQuery");
    const run = vi.spyOn(backend(), "queryRun");
    for (const raw of ["{{query (task TODO)}} needle", "needle\n#+BEGIN_QUERY\n{:query [:find ?b :where [?b :block/content \"x\"]]}\n#+END_QUERY"]) {
      const hits = load(raw);
      hits("needle", [0]);
      hits("needle", [0], true);
    }
    load("{{query (task TODO)}}")("TODO", [0]);
    for (let k = 0; k < 10; k++) await new Promise((r) => setTimeout(r, 0));
    await new Promise((r) => setTimeout(r, 50));
    expect(parse.mock.calls.length).toBeGreaterThan(0); // the macros were drawn
    expect(run).not.toHaveBeenCalled();
    expect(renderedBlocks.has("p0")).toBe(false);
    // The same block mounted for real does run its query: the count above can see one.
    const { dispose } = mount(() => <Block id="p0" />);
    try {
      await vi.waitFor(() => expect(run).toHaveBeenCalled());
    } finally {
      dispose();
    }
  });

  it("refuses a raw that already holds the sentinel, and a hit with no exact source", () => {
    expect(load("foo  bar")("foo", [0])).toEqual([null]);
    expect(load("a\nb later ab")("ab", [0, 1])).toEqual([null, { start: 10, end: 12 }]); // the first is drawn across a soft break
  });

  it("F10: Replace All over 4,000 hits in one block is two proof draws, and time linear in the block", () => {
    const run = (n: number) => {
      const hits = load(Array.from({ length: n }, () => "a").join(" "));
      const ordinals = Array.from({ length: n }, (_, i) => i);
      const t0 = performance.now();
      const out = hits("a", ordinals, true);
      const ms = performance.now() - t0;
      expect(out.every((r, i) => r?.start === 2 * i)).toBe(true);
      expect(draws.n).toBe(2);
      return ms;
    };
    run(500); // warm
    const small = run(1000), large = run(4000);
    // Linear: four times the block costs about four times as much; quadratic would be sixteen.
    expect(large / small).toBeLessThan(9);
  });
});

import { afterEach, describe, expect, it, vi } from "vitest";
import { resetSharedQueryResultsForTests, sharedQueryResult } from "./query/queryResultCache";

afterEach(resetSharedQueryResultsForTests);

describe("shared query results", () => {
  it("coalesces identical concurrent pane requests and shares the DTO", async () => {
    const value = { rev: "2", answer: [{ page: "P", blocks: [] }] };
    const load = vi.fn(async () => value);
    const [a, b] = await Promise.all([
      sharedQueryResult("graph-a:1", "simple:q", 2n, load),
      sharedQueryResult("graph-a:1", "simple:q", 2n, load),
    ]);
    expect(load).toHaveBeenCalledTimes(1);
    expect(a).toBe(b);
  });

  it("does not share across revisions or graph epochs", async () => {
    let call = 0;
    const load = vi.fn(async () => ({ rev: String(++call), answer: { call } }));
    await sharedQueryResult("graph-a:1", "simple:q", 1n, load);
    await sharedQueryResult("graph-a:1", "simple:q", 2n, load);
    await sharedQueryResult("graph-a:2", "simple:q", 2n, load);
    expect(load).toHaveBeenCalledTimes(3);
  });

  it("does not let a late old-graph result populate the new scope", async () => {
    let finishOld!: (value: { graph: string }) => void;
    const old = sharedQueryResult(
      "graph-a:1",
      "simple:q:rev-1",
      1n,
      () => new Promise<{ graph: string }>((resolve) => { finishOld = resolve; })
        .then(answer => ({ rev: "1", answer })),
    );
    const fresh = { rev: "1", answer: { graph: "b" } };
    await sharedQueryResult("graph-b:2", "simple:q:rev-1", 1n, async () => fresh);
    finishOld({ graph: "a" });
    await old;
    const load = vi.fn(async () => ({ rev: "1", answer: { graph: "b-second" } }));
    const again = await sharedQueryResult("graph-b:2", "simple:q:rev-1", 1n, load);
    expect(load).not.toHaveBeenCalled();
    expect(again).toBe(fresh);
  });

  it("drops failed in-flight work so a retry can run", async () => {
    const fail = vi.fn(async () => { throw new Error("nope"); });
    await expect(sharedQueryResult("graph-a:1", "q", 0n, fail)).rejects.toThrow("nope");
    const value = { rev: "0", answer: { ok: true } };
    const ok = vi.fn(async () => value);
    await expect(sharedQueryResult("graph-a:1", "q", 0n, ok)).resolves.toEqual(value);
    expect(ok).toHaveBeenCalledTimes(1);
  });
});

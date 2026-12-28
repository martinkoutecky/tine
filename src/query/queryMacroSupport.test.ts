// GH #619 item 9: a "Pages and blocks" family that the engine counted past what it returned (a `sample`)
// must say so. `resultTruncated` is the one place that decides it.
import { describe, expect, it } from "vitest";
import { followQueryMacro, resultTruncated } from "./queryMacroSupport";
import { queryMacroExtents } from "../text";
import type { QueryResult } from "./queryIr";

const pages = (n: number, matched?: number): QueryResult => ({
  anchor: "page",
  pages: Array.from({ length: n }, (_, i) => ({ path: `pages/P${i}.md`, name: `P${i}`, kind: "page" as const, properties: [] })),
  diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: n, matched_total: matched, exceeded: false,
});
const blocks = (n: number, matched?: number): QueryResult => ({
  anchor: "block",
  groups: [{ page: "A", kind: "page", blocks: Array.from({ length: n }, (_, i) => ({ id: `b${i}`, raw: `b${i}`, collapsed: false, children: [] })) }],
  diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: n, matched_total: matched, exceeded: false,
} as unknown as QueryResult);

describe("resultTruncated", () => {
  it("is true when the engine counted more pages than it returned", () => {
    expect(resultTruncated(pages(3, 10))).toBe(true);
  });
  it("is true when the engine counted more blocks than it returned", () => {
    expect(resultTruncated(blocks(2, 5))).toBe(true);
  });
  it("is false for a complete answer", () => {
    expect(resultTruncated(pages(3, 3))).toBe(false);
    expect(resultTruncated(blocks(2, 2))).toBe(false);
  });
  it("is false when the engine reports no count", () => {
    expect(resultTruncated(pages(3))).toBe(false);
  });
});

describe("the query a text is typed for, followed through a change of its block", () => {
  interface Placed { id: number; text: string }
  const TEXTS = ["#a", "#b", "#c"];
  const raw = (list: Placed[]) => list.map(({ text }) => `x {{tine-query ${text}}} y`).join("\n");
  const place = (list: Placed[], at: number) => ({ raw: raw(list), all: queryMacroExtents(raw(list)), at });
  const lists = [1, 2, 3, 4].reduce<Placed[][][]>((all, n) => [...all, (all[n - 1])
    .flatMap((list) => TEXTS.map((text) => [...list, { id: n, text }]))], [[[]]]).flat().filter((list) => list.length);
  /** Every list that one change, removal, addition or exchange makes of `list`. */
  const oneStep = (list: Placed[]) => ({
    changed: list.flatMap((each, i) => [...TEXTS, "#new"].filter((text) => text !== each.text).map((text) => list.with(i, { ...each, text }))),
    removed: list.map((_, i) => list.toSpliced(i, 1)),
    added: [...list, null].flatMap((_, i) => [...TEXTS, "#new"].map((text) => list.toSpliced(i, 0, { id: 0, text }))),
    exchanged: list.flatMap((one, i) => list.slice(i + 1).flatMap((two, n) => one.text === two.text ? []
      : [list.with(i, two).with(i + 1 + n, one)])),
  });

  it("is that query or none, for every list of up to four queries and every single change", () => {
    let cases = 0;
    for (const list of lists) for (const [at, target] of list.entries()) for (const [step, results] of Object.entries(oneStep(list))) for (const after of results) {
      cases++;
      const found = followQueryMacro(place(list, at), raw(after), true), what = `${step}: ${raw(list)} -> ${raw(after)}, ${at}`;
      const it = found && after[found.at];
      // Two equal queries that changed places with a third look like the third one moved: only the text tells.
      if (found) expect(step === "exchanged" ? it!.text : it!.id, what).toBe(step === "exchanged" ? target.text : target.id);
      const equal = (all: Placed[]) => all.filter(({ text }) => text === target.text).length;
      if (step === "changed" || equal(after) === equal(list)) expect(found, what).toBeDefined();
    }
    expect(cases).toBeGreaterThan(5_000);
  });

  it("is found between two others that change together", () => {
    const list = TEXTS.map((text, id) => ({ id, text }));
    expect(followQueryMacro(place(list, 1), raw([{ id: 0, text: "#x" }, list[1], { id: 2, text: "#y" }]), true)?.at).toBe(1);
  });

  it("once lost, is found by its text only, never by its place", () => {
    const before = place([{ id: 1, text: "#a" }], 0);
    expect(followQueryMacro(before, "", true)).toBeUndefined();
    expect(followQueryMacro(before, raw([{ id: 2, text: "#b" }]), false)).toBeUndefined();
    expect(followQueryMacro(before, raw([{ id: 2, text: "#b" }, { id: 1, text: "#a" }]), false)?.at).toBe(1);
  });
});

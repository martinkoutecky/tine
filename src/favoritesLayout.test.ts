// Family 22 (master 7cefc9a7c, d5bb17858, 7b162cb8d): the arrangement model.
import { describe, expect, it } from "vitest";
import type { BlockDto } from "./types";
import { favoritesArrangementBlocks } from "./document";
import {
  type FavLayout, blockFavoriteNode, favoriteNode, groupName, keepRows, labelNode, layoutFromBlocks, layoutMembers, layoutToMarkdown,
  moveNode, resolveDrop, uniqueGroupName, visibleRows, withGroupName,
} from "./favoritesLayout";

const block = (raw: string, children: BlockDto[] = [], collapsed = false): BlockDto => ({ id: raw, raw, collapsed, children });
const read = (blocks: BlockDto[]) => layoutFromBlocks(favoritesArrangementBlocks(blocks, "md"));
const fav = (name: string, children: FavLayout = []) => ({ ...favoriteNode(name), children });
const label = (name: string, children: FavLayout = []) => ({ ...labelNode(name), children });
const names = (layout: FavLayout) => layoutMembers(layout).map((f) => f.name);

describe("a group's name", () => {
  const PARTS = {
    md: ["Work", "TODO Žluť 🐎", "  more  ", "", "id:: 1", "note:: Work", "```\nid:: code\n```", "SCHEDULED: <2026-01-01 Thu>", ":LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00:00]\n:END:", "> Work"],
    org: ["Work", "TODO Žluť 🐎", "  more  ", "", ":PROPERTIES:\n:id: 1\n:END:", ":PROPERTIES:\n:note: Work\n:END:", "id:: 1", "#+BEGIN_SRC\n:id: code\n#+END_SRC", "SCHEDULED: <2026-01-01 Thu>", ":LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00:00]\n:END:"],
  };
  it.each(["md", "org"] as const)("a rename changes the title's words and no other byte, whatever the bullet holds (%s)", (format) => {
    const parts = PARTS[format];
    const raws = parts.flatMap((a) => [a, ...parts.flatMap((b) => [`${a}\n${b}`, ...parts.map((c) => `${a}\n${b}\n${c}`)])]).filter((raw) => raw.trim());
    let nameless = 0;
    for (const raw of raws) {
      const read = (text: string) => layoutFromBlocks(favoritesArrangementBlocks([block(text)], format), format)[0];
      const node = read(raw), name = groupName(node), named = withGroupName(node, "Zq x");
      expect(name).toBe(name.trim());
      expect(name).not.toMatch(format === "md" ? /\n|^(id|note):: |^:/ : /\n|^:/); // `id:: 1` is plain text in Org
      expect(groupName(named)).toBe("Zq x");
      if (name) expect(withGroupName(named, name).raw).toBe(raw);
      else {
        nameless += 1;
        expect([`Zq x${raw}`, `Zq x\n${raw}`]).toContain(named.raw);
      }
      expect([raw, groupName(read(named.raw))]).toEqual([raw, "Zq x"]);
    }
    expect(nameless).toBeGreaterThan(5);
  });
});

describe("page round trip", () => {
  it("GH #570: block-reference rows retain identity and nesting without entering config page membership", () => {
    const uuid = "57000000-0000-4000-8000-000000000001";
    const layout = read([block("Work", [block(`((${uuid}))`), block("[[Alpha]]")])]);
    expect(layout[0].children[0]).toMatchObject({ target: null, blockId: uuid });
    expect(names(layout)).toEqual(["Alpha"]);
    expect(read([block(`code \`((${uuid}))\``)])[0].blockId).toBeUndefined();
  });
  it("reads favorites, labels and nesting to any depth, verbatim", () => {
    const layout = read([
      block("[[Alpha]]"),
      block("Work", [block("[[Beta]]"), block("Active", [block("[[Gamma]]")])]),
      block("[[Delta]]", [block("[[Epsilon]]")]),
      block("see [[Zeta]] later"),
      block("  ", [block("[[Kept]]")]),
    ]);
    expect(names(layout)).toEqual(["Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Kept"]);
    expect(layout[3]).toMatchObject({ target: null, raw: "see [[Zeta]] later" });
    expect(layoutToMarkdown(layout)).toBe(
      "- [[Alpha]]\n- Work\n\t- [[Beta]]\n\t- Active\n\t\t- [[Gamma]]\n- [[Delta]]\n\t- [[Epsilon]]\n- see [[Zeta]] later\n- [[Kept]]\n");
    expect(layoutToMarkdown([])).toBe("");
  });

  it("classifies a journal title as a journal favorite", () => {
    expect(layoutMembers([favoriteNode("Aug 25th, 2026")])).toEqual([{ name: "Aug 25th, 2026", kind: "journal" }]);
  });
});

describe("group names", () => {
  const layout = [fav("A"), label("Work", [fav("B", [fav("C")])])];
  it("names a new label without colliding at any depth", () => {
    expect(uniqueGroupName(layout, "work")).toBe("work 2");
  });
});

describe("rows, drops and moves", () => {
  const layout = [fav("A"), label("Work", [fav("B")]), fav("C")];
  const rows = visibleRows(layout);
  it("walks pre-order with depth and hides a collapsed row's subtree", () => {
    expect(rows.map((r) => [r.node.raw, r.depth])).toEqual([["[[A]]", 0], ["Work", 0], ["[[B]]", 1], ["[[C]]", 0]]);
    expect(visibleRows([{ ...label("Work", [fav("B")]), collapsed: true }])).toHaveLength(1);
  });
  it("clamps depth to one under the row above and no shallower than the row below", () => {
    expect(resolveDrop(rows, 2, 5)).toEqual({ parent: [1], index: 0, depth: 1 });
    expect(resolveDrop(rows, 3, 0)).toEqual({ parent: [], index: 2, depth: 0 });
    expect(resolveDrop(rows, 0, 3)).toEqual({ parent: [], index: 0, depth: 0 });
  });
  it("moves into a label, carries a subtree, reorders post-removal, refuses self-nesting", () => {
    expect(names(moveNode(layout, [0], [1], 1))).toEqual(["B", "A", "C"]);
    expect(layoutToMarkdown(moveNode(layout, [1], [], 2))).toBe("- [[A]]\n- [[C]]\n- Work\n\t- [[B]]\n");
    expect(names(moveNode(layout, [0], [], 1))).toEqual(["B", "A", "C"]);
    expect(moveNode(layout, [1], [1, 0], 0)).toBe(layout);
  });
  it("expands a collapsed row it drops into", () => {
    const moved = moveNode([fav("A"), { ...label("Work", [fav("B")]), collapsed: true }], [0], [1], 0);
    expect(moved[0].collapsed).toBeUndefined();
    expect(names(moved)).toEqual(["A", "B"]);
  });
});

describe("which row is which after a change", () => {
  const shownAs = (layout: FavLayout) => keepRows([], layout);
  const all = (layout: FavLayout): FavLayout => layout.flatMap((node) => [node, ...all(node.children)]);
  const ids = (layout: FavLayout) => all(layout).map((node) => node.row);
  /** Rows of `next` as places in the shown pre-order (-1: a new row). */
  const from = (shown: FavLayout, next: FavLayout) => { const old = shownAs(shown); return ids(keepRows(old, next)).map((id) => ids(old).indexOf(id)); };
  const A = fav("A"), B = fav("B"), C = fav("C");
  const group = (raw: string) => ({ ...label("W"), raw }); // named W
  it.each<[string, FavLayout, FavLayout, number[]]>([
    ["the same list read anew", [A, label("Work", [B]), blockFavoriteNode("u")], [A, label("Work", [B]), blockFavoriteNode("u")], [0, 1, 2, 3]],
    ["reordered, one added, one gone", [A, B, C], [C, fav("X"), A], [2, -1, 0]],
    ["a link is not a group of the same text", [label("A")], [A], [-1]],
    ["two groups of one name, swapped", [label("W", [A]), label("W", [B])], [label("W", [B]), label("W", [A])], [2, 3, 0, 1]],
    ["the first of them gone", [label("W", [A]), label("W", [B])], [label("W", [B, C])], [2, 3, -1]],
    ["one row moved between them", [label("W", [A]), label("W", [B])], [label("W"), label("W", [A, B])], [0, 2, 1, 3]],
    ["two empty ones, the first gone", [label("W"), A, label("W")], [A, label("W")], [1, 2]],
    ["two empty ones, the second gone", [label("W"), A, label("W")], [label("W"), A], [0, 1]],
    ["a page listed twice, one gone", [A, label("W", [A])], [label("W", [A])], [1, 2]],
    ["two of one name, the first of them with another bullet gone", [group("W\nid:: 1"), group("W\nid:: 2")], [group("W\nid:: 2")], [1]],
    ["a property added to a group", [label("V"), label("W")], [group("W\nid:: 1"), label("V")], [1, 0]],
    ["a group renamed", [label("W", [A, B])], [label("V", [A, B])], [0, 1, 2]],
    ["a group gone, its row in a new group with another", [label("W", [A]), B], [label("V", [A, B])], [-1, 1, 2]],
    ["an empty group gone, another one there", [A, label("W")], [A, label("V")], [0, -1]],
  ])("%s", (_what, shown, next, expected) => expect(from(shown, next)).toEqual(expected));

  it("over random lists: every row has one identity, an own edit's is kept, and a kept row stands for the same thing", () => {
    let seed = 7;
    const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
    const list = (depth: number): FavLayout => Array.from({ length: random(4) }, () => {
      const make = random(2) ? label : fav;
      return make("ABC"[random(3)], depth ? list(depth - 1) : []);
    });
    for (let round = 0; round < 500; round += 1) {
      const old = shownAs(list(2)), next = keepRows(old, list(2));
      expect(new Set(ids(next)).size).toBe(ids(next).length);
      expect(ids(next)).not.toContain(undefined);
      const was = new Map(all(old).map((node) => [node.row, node]));
      for (const node of all(next)) if (was.has(node.row)) expect(was.get(node.row)!.target).toBe(node.target);
      // No row is new while a shown one of its name is left over.
      const lost = new Set(all(old).filter((node) => !ids(next).includes(node.row)).map((node) => node.raw));
      for (const node of all(next)) if (!was.has(node.row)) expect(lost).not.toContain(node.raw);
      if (next.length > 1) expect(ids(keepRows(next, moveNode(next, [0], [], 1))).sort()).toEqual(ids(next).sort());
      expect(layoutToMarkdown(keepRows(old, next))).toBe(layoutToMarkdown(next));
    }
  });
});

import { afterEach, expect, it, vi } from "vitest";
import * as parse from "../render/parse";
import { applyOutlineChange, outlineChange, type OutlineChange, type OutlineVerb } from "./kernel";
import { doc } from "./model";
import { loadFeed, resetStore } from "./workingSet";

type Patch = OutlineChange["pages"][number];

function patch(name: string, key: string, raw: string): Patch {
  return { name, upserts: [{ key, raw, children: [] }], deleted: [], kinds: ["save-block"] };
}

function answer(pages: Patch[], transfers: OutlineChange["transfers"] = []) {
  return JSON.stringify({ ok: { pages, focus: null, notices: [], keys_used: 0, transfers } });
}

afterEach(() => {
  vi.restoreAllMocks();
  resetStore();
});

it("only accepts upserts of loaded blocks shown to the kernel", () => {
  const load = () => {
    resetStore();
    const pages = [["P", ["read", "beside", "far"]], ["Other", ["foreign"]]] as const;
    loadFeed(pages.map(([name, keys]) => ({
      name, title: name, kind: "page", format: "md", pre_block: null, read_only: false,
      blocks: keys.map(id => ({ id, raw: `original ${id}`, collapsed: false, children: [] })),
    })));
  };
  const split: OutlineVerb = { verb: "split", key: "read", raw_offset: 4, force_child: false, children_visible: false, keep_start_in_scope: false };
  const apply = vi.spyOn(parse, "outlineApply");

  for (const [key, owner] of [["foreign", "Other"], ["far", "P"]]) {
    load();
    apply.mockReturnValueOnce(answer([patch("P", key, "replacement")]));
    const change = outlineChange(split, ["P"]);
    if (!("refused" in change)) applyOutlineChange(change);
    expect.soft(change, key).toEqual({ refused: "no_outline_step" });
    expect.soft(doc.byId[key], key).toMatchObject({ page: owner, raw: `original ${key}` });
  }

  load();
  const edited = [patch("P", "read", "edited")];
  apply.mockReturnValueOnce(answer(edited));
  expect(outlineChange(split, ["P"])).toEqual({ pages: edited, focus: null, notices: [], keysUsed: 0, transfers: [] });

  const moved: Patch[] = [
    { name: "P", roots: ["beside", "far"], upserts: [], deleted: ["read"], kinds: ["move-blocks"] },
    { ...patch("Other", "read", "original read"), roots: ["read", "foreign"], kinds: ["move-blocks"] },
  ];
  const transfers: OutlineChange["transfers"] = [["P", "Other"]];
  apply.mockReturnValueOnce(answer(moved, transfers));
  expect(outlineChange({ verb: "move_to", keys: ["read"], to: { at: "slot", page: "Other", parent: null, index: 0 } }, ["P", "Other"]))
    .toEqual({ pages: moved, focus: null, notices: [], keysUsed: 0, transfers });

  const retried = [patch("P", "far", "edited on retry")];
  apply.mockReturnValueOnce(JSON.stringify({ refused: "incomplete" })).mockReturnValueOnce(answer(retried));
  expect(outlineChange(split, ["P"])).toEqual({ pages: retried, focus: null, notices: [], keysUsed: 0, transfers: [] });
});

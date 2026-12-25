import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { parseBody } from "../text/facets";
import { labelText } from "../text/labelText";
import { blockPageReadOnly, formatForBlock, insertOutlineAfter, node as docNode, resetStore, undo, withUndoUnit } from "../document";
import { visibleBody } from "../render/block";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { setToasts, toasts } from "../toasts";
import {
  canConvertPipeTableToGrid,
  convertGridToPipeTable,
  convertPipeTableToGrid,
  escapedPipeCellsRoundTrip,
  matrixGridNode,
} from "./conversions";

beforeAll(() => initParser());

beforeEach(() => {
  resetStore();
  setToasts([]);
});

function page(roots: string[]): FeedPage {
  return {
    name: "Sheet",
    kind: "page",
    title: "Sheet",
    preBlock: null,
    roots,
    format: "md",
    readOnly: false,
    guide: false, ...pageNow(),
  };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function load(byId: Record<string, StoreNode>, roots: string[]) {
  setDoc({ byId, pages: [page(roots)], feed: ["Sheet"], loaded: true });
}

function grid(raw = "Grid\ntine.view:: grid", matrix: readonly (readonly string[])[] = [["A", "B"], ["C"]]) {
  const byId: Record<string, StoreNode> = { grid: node("grid", raw, null, []) };
  matrix.forEach((row, r) => {
    const rowId = `r${r}`;
    byId[rowId] = node(rowId, "", "grid", []);
    byId.grid.children.push(rowId);
    row.forEach((cell, c) => {
      const cellId = `c${r}-${c}`;
      byId[cellId] = node(cellId, cell, rowId);
      byId[rowId].children.push(cellId);
    });
  });
  load(byId, ["grid"]);
}

function rawMatrix(id: string): string[][] {
  return (doc.byId[id]?.children ?? []).map((rowId) =>
    (doc.byId[rowId]?.children ?? []).map((cellId) => doc.byId[cellId]?.raw ?? ""),
  );
}

// The production drop path (filedrop.ts) inserts `matrixGridNode` through
// `insertOutlineAfter` inside its own undo unit; these mirror that for the test.
function insertMatrixGridAfter(afterId: string, title: string, matrix: readonly (readonly string[])[]): string | null {
  const target = docNode(afterId);
  if (!target || blockPageReadOnly(afterId)) return null;
  return withUndoUnit("file-drop", [target.page], () => insertOutlineAfter(afterId, [matrixGridNode(title, matrix)])) ?? null;
}

function gridVisibleMatrix(id: string): string[][] {
  return (docNode(id)?.children ?? []).map((rowId) =>
    (docNode(rowId)?.children ?? []).map((cellId) => visibleBody(docNode(cellId)?.raw ?? "", formatForBlock(cellId)).join("\n")),
  );
}

function lastToast(): string {
  return toasts()[toasts().length - 1]?.message ?? "";
}

describe("sheet pipe-table/grid conversions", () => {
  it("offers conversion for a markdown block holding a parsed table, wherever it stands", () => {
    load({ b: node("b", "Title\n| A | B |\n| --- | --- |\n| 1 | 2 |", null) }, ["b"]);
    expect(canConvertPipeTableToGrid("b")).toBe(true);

    load({ b: node("b", "Title\n| A | B |\n| --- | --- |\n| 1 | 2 |\nAfter", null) }, ["b"]);
    expect(canConvertPipeTableToGrid("b")).toBe(true);

    load({ b: node("b", "Title\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n| C | D |\n| --- | --- |", null) }, ["b"]);
    expect(canConvertPipeTableToGrid("b")).toBe(true); // offered; the conversion says why it refuses

    load({ b: node("b", "Title only", null) }, ["b"]);
    expect(canConvertPipeTableToGrid("b")).toBe(false);
  });

  it("converts a pipe table to grid rows/cells, preserving source cell markup and undoing as one unit", () => {
    load(
      {
        b: node(
          "b",
          "Title\nowner:: Ada\n\nIntro\n| A | B |\n| --- | --- |\n| **bold** | [[Page]] |\n|  | tail |",
          null,
        ),
      },
      ["b"],
    );
    const before = pageToDto("Sheet");

    expect(convertPipeTableToGrid("b")).toBe(true);

    expect(doc.byId.b.raw).toBe("Title\nowner:: Ada\ntine.view:: grid\ntine.header:: true\n\nIntro");
    expect(rawMatrix("b")).toEqual([
      ["A", "B"],
      ["**bold**", "[[Page]]"],
      ["", "tail"],
    ]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("refuses pipe-table conversion when existing children would collide with grid rows", () => {
    load(
      {
        b: node("b", "Title\n| A |\n| --- |\n| 1 |", null, ["child"]),
        child: node("child", "Existing", "b"),
      },
      ["b"],
    );
    const before = pageToDto("Sheet");

    expect(canConvertPipeTableToGrid("b")).toBe(true);
    expect(convertPipeTableToGrid("b")).toBe(false);

    expect(pageToDto("Sheet")).toEqual(before);
    expect(lastToast()).toContain("children would collide");
  });

  it("converts a grid to a canonical pipe table, drops sheet config, deletes children, and undoes as one unit", () => {
    grid("Title\nowner:: Ada\ntine.view:: grid\ntine.header:: true\ntine.col-widths:: 0=120", [
      ["A", "B"],
      ["**bold**", "[[Page]]"],
      ["short"],
    ]);
    const before = pageToDto("Sheet");

    expect(convertGridToPipeTable("grid")).toBe(true);

    expect(doc.byId.grid.raw).toBe("Title\nowner:: Ada\n| A | B |\n| --- | --- |\n| **bold** | [[Page]] |\n| short |");
    expect(doc.byId.grid.children).toEqual([]);
    expect(doc.byId["r0"]).toBeUndefined();
    expect(doc.byId["c1-1"]).toBeUndefined();

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("keeps non-property body lines of the host verbatim when converting grid to table", () => {
    // regression: a rebuild-from-facets inverse silently dropped body lines
    grid("Title\na note under the title\ntine.view:: grid", [["A"]]);

    expect(convertGridToPipeTable("grid")).toBe(true);
    expect(doc.byId.grid.raw).toBe("Title\na note under the title\n| A |");
  });

  it("converts a grid with no title line, leaving only the table", () => {
    grid("tine.view:: grid", [["A"]]);

    expect(convertGridToPipeTable("grid")).toBe(true);
    expect(doc.byId.grid.raw).toBe("| A |");
  });

  it("round-trips canonical pipe table bytes through grid and back", () => {
    const raw = "Title\nowner:: Ada\n| A | B |\n| --- | --- |\n| **bold** | [[Page]] |";
    load({ b: node("b", raw, null) }, ["b"]);

    expect(convertPipeTableToGrid("b")).toBe(true);
    expect(convertGridToPipeTable("b")).toBe(true);

    expect(doc.byId.b.raw).toBe(raw);
  });

  it("preserves the cell matrix through grid to table to grid", () => {
    grid("Title\ntine.view:: grid", [["A", "B"], ["C"]]);

    expect(convertGridToPipeTable("grid")).toBe(true);
    expect(doc.byId.grid.raw).toBe("Title\n| A | B |\n| C |");
    expect(convertPipeTableToGrid("grid")).toBe(true);

    expect(rawMatrix("grid")).toEqual([["A", "B"], ["C"]]);
    expect(gridVisibleMatrix("grid")).toEqual([["A", "B"], ["C"]]);
  });

  it("verifies escaped pipes do not currently round-trip through lsdoc table cells", () => {
    expect(escapedPipeCellsRoundTrip()).toBe(false);
    const table = parseBody("T\n| a\\|b | c |\n| --- | --- |\n| x | y |", "md").find((b) => b.kind === "table");
    if (!table || table.kind !== "table") throw new Error("expected table");
    expect(table.header?.map((cell) => labelText(cell, "bare"))).not.toEqual(["a|b", "c"]);
  });

  it("refuses grid-to-table cells containing pipe while escaped pipes do not round-trip", () => {
    grid("Title\ntine.view:: grid", [["A|B"]]);
    const before = pageToDto("Sheet");

    expect(convertGridToPipeTable("grid")).toBe(false);

    expect(pageToDto("Sheet")).toEqual(before);
    expect(lastToast()).toContain("does not round-trip \\|");
  });

  it("refuses grid-to-table rows or cells that would lose non-table structure", () => {
    const cases: Array<[string, Record<string, StoreNode>, string]> = [
      [
        "row text",
        {
          grid: node("grid", "Grid\ntine.view:: grid", null, ["r0"]),
          r0: node("r0", "not empty", "grid", ["c0"]),
          c0: node("c0", "A", "r0"),
        },
        "row blocks must be empty",
      ],
      [
        "cell children",
        {
          grid: node("grid", "Grid\ntine.view:: grid", null, ["r0"]),
          r0: node("r0", "", "grid", ["c0"]),
          c0: node("c0", "A", "r0", ["nested"]),
          nested: node("nested", "child", "c0"),
        },
        "cells with children",
      ],
      [
        "multiline cell",
        {
          grid: node("grid", "Grid\ntine.view:: grid", null, ["r0"]),
          r0: node("r0", "", "grid", ["c0"]),
          c0: node("c0", "A\nB", "r0"),
        },
        "single-line",
      ],
      [
        "hidden cell property",
        {
          grid: node("grid", "Grid\ntine.view:: grid", null, ["r0"]),
          r0: node("r0", "", "grid", ["c0"]),
          c0: node("c0", "A\nid:: abc", "r0"),
        },
        "cell hidden properties",
      ],
      [
        "hidden row property",
        {
          grid: node("grid", "Grid\ntine.view:: grid", null, ["r0"]),
          r0: node("r0", "id:: row", "grid", ["c0"]),
          c0: node("c0", "A", "r0"),
        },
        "row hidden properties",
      ],
    ];

    for (const [_name, byId, reason] of cases) {
      resetStore();
      setToasts([]);
      load(byId, ["grid"]);
      const before = pageToDto("Sheet");

      expect(convertGridToPipeTable("grid")).toBe(false);

      expect(pageToDto("Sheet")).toEqual(before);
      expect(lastToast()).toContain(reason);
    }
  });

  it("refuses grid-to-table oversize grids", () => {
    grid("Title\ntine.view:: grid", [Array.from({ length: 31 }, (_, i) => `c${i}`)]);
    const before = pageToDto("Sheet");

    expect(convertGridToPipeTable("grid")).toBe(false);

    expect(pageToDto("Sheet")).toEqual(before);
    expect(lastToast()).toContain("30 columns by 200 rows");
  });

  it("inserts a fake delimited matrix as a grid block with one undo unit", () => {
    load({ anchor: node("anchor", "After me", null) }, ["anchor"]);
    const before = pageToDto("Sheet");

    const inserted = insertMatrixGridAfter("anchor", "People", [["Name", "Role"], ["Ada", "[[Math]]"]]);

    expect(inserted).toBeTruthy();
    expect(doc.byId[inserted!].raw).toBe("People\ntine.view:: grid\ntine.header:: true");
    expect(rawMatrix(inserted!)).toEqual([["Name", "Role"], ["Ada", "[[Math]]"]]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });
});

describe("grid to pipe table admission bound (og C, I-22)", () => {
  it("refuses an oversized grid by its row count before visiting its rows", () => {
    grid();
    // 300,000 row ids: the refusal must come from the count, not from mapping
    // every row (whose spread into Math.max exceeds the engine argument limit).
    setDoc("byId", "grid", "children", Array.from({ length: 300_000 }, (_, i) => `missing-${i}`));
    expect(() => convertGridToPipeTable("grid")).not.toThrow();
    expect(toasts().at(-1)?.message).toContain("larger than 30 columns by 200 rows");
  });
});

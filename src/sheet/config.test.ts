import { beforeAll, describe, expect, it, vi } from "vitest";
import {
  parseFields,
  parseTableColumnWidths,
  serializeColAggregates,
  serializeColWidths,
  parseAuthoredFields,
  serializeFields,
  serializeTableColumnWidths,
  sheetConfig,
  sheetConfigFromRaw,
} from "./config";
import { initParser } from "../text/parse";

// sheetConfigFromRaw reads properties through the one lsdoc-backed recognizer
// (facetsOf), which needs the wasm parser initialized.
beforeAll(() => initParser());

describe("sheetConfig", () => {
  it("round-trips table widths by stable field identity and rejects malformed widths", () => {
    const widths = new Map([["title", 240], ["prop:my field", 170]]);
    const encoded = serializeTableColumnWidths(widths);
    expect([...parseTableColumnWidths(encoded)]).toEqual([["prop:my field", 170], ["title", 240]]);
    expect([...parseTableColumnWidths("title=0;title=99999;bad%escape=100")]).toEqual([]);
  });
  it("reads grid view, header, and positional column widths", () => {
    const cfg = sheetConfig([
      ["tine.view", "grid"],
      ["tine.header", "true"],
      ["tine.col-widths", "0=120;2=200"],
      ["tine.col-aggregates", "0=sum;2=average"],
    ]);

    expect(cfg.view).toBe("grid");
    expect(cfg.header).toBe(true);
    expect(cfg.fields).toEqual([]);
    expect(Array.from(cfg.colWidths.entries())).toEqual([
      [0, 120],
      [2, 200],
    ]);
    expect(Array.from(cfg.colAggregates.entries())).toEqual([
      ["0", "sum"],
      ["2", "average"],
    ]);
  });

  it("matches keys and boolean values case-insensitively", () => {
    const cfg = sheetConfig([
      ["Tine.View", "BOARD"],
      ["TINE.HEADER", "TRUE"],
    ]);

    expect(cfg.view).toBe("board");
    expect(cfg.header).toBe(true);
  });

  it("degrades unknown view values to plain outline", () => {
    expect(sheetConfig([["tine.view", "calendar"]]).view).toBe(null);
    expect(sheetConfig([["tine.view", "list"]]).view).toBe(null);
  });

  it("skips malformed width entries without throwing", () => {
    const cfg = sheetConfig([
      ["tine.col-widths", "0=120; nope; 2 = 88 ; -1=10; 3=wide; 4=0"],
      ["tine.col-aggregates", "0=sum; bad ; prop:qty = median ; 2=nope"],
    ]);

    expect(Array.from(cfg.colWidths.entries())).toEqual([
      [0, 120],
      [2, 88],
      [4, 0],
    ]);
    expect(Array.from(cfg.colAggregates.entries())).toEqual([
      ["0", "sum"],
      ["prop:qty", "median"],
    ]);
  });

  it("serializes positional column widths in the parser-owned grammar", () => {
    expect(serializeColWidths(new Map([[2, 88], [0, 120]]))).toBe("0=120;2=88");
    expect(serializeColWidths(new Map([[1, 40.4], [-1, 20], [3, Number.NaN]]))).toBe("1=40");
  });

  it("serializes column aggregates in the parser-owned grammar", () => {
    expect(serializeColAggregates(new Map([["prop:qty", "sum"], ["state", "checked"], ["0", "average"]]))).toBe(
      "0=average;prop:qty=sum;state=checked"
    );
    expect(serializeColAggregates(new Map([["bad;key", "sum"], ["1", "not-real" as never]]))).toBe("");
  });

  it("ignores non-tine properties", () => {
    const cfg = sheetConfig([
      ["title", "Project"],
      ["query-table", "true"],
    ]);

    expect(cfg.view).toBe(null);
    expect(cfg.header).toBe(false);
    expect(cfg.colWidths.size).toBe(0);
    expect(cfg.colAggregates.size).toBe(0);
    expect(cfg.fields).toEqual([]);
  });

  it("reads sheet config directly from md properties and org drawers", () => {
    expect(sheetConfigFromRaw("Grid\ntine.view:: grid", "md").view).toBe("grid");
    expect(sheetConfigFromRaw("Grid\ntine.col-aggregates:: prop:qty=sum", "md").colAggregates.get("prop:qty")).toBe("sum");
    expect(
      sheetConfigFromRaw("Grid\n:PROPERTIES:\n:tine.view: grid\n:tine.header: true\n:END:", "org")
    ).toMatchObject({ view: "grid", header: true });
  });

  it("parses valid field schemas including builtin and enum entries", () => {
    expect(parseFields("state=state;owner=text;qty=number;status=enum:todo, doing,done;assignee=ref")).toEqual([
      { field: "state", type: "builtin" },
      { field: "prop:owner", type: "text" },
      { field: "prop:qty", type: "number" },
      { field: "prop:status", type: { enum: ["todo", "doing", "done"] } },
      { field: "prop:assignee", type: "ref" },
    ]);
  });

  it("skips malformed field schema entries without throwing", () => {
    expect(
      parseFields(
        [
          "state=text",
          "owner=unknown",
          "empty=enum:",
          "bad[[name=text",
          "hash=enum:todo,#done",
          "tick=enum:`bad`",
          "dup=text",
          "dup=number",
          "ok=checkbox",
        ].join(";")
      )
    ).toEqual([
      { field: "prop:dup", type: "text" },
      { field: "prop:ok", type: "checkbox" },
    ]);
  });

  it("reads tine.fields as part of the sheet config", () => {
    const cfg = sheetConfig([["tine.fields", "state=state;done=checkbox"]]);
    expect(cfg.fields).toEqual([
      { field: "state", type: "builtin" },
      { field: "prop:done", type: "checkbox" },
    ]);
  });

  it("reads tine.filter as a decoded formula expression", () => {
    const cfg = sheetConfig([["tine.filter", String.raw`"( (x)" + "\#tag"`]]);
    expect(cfg.filter).toBe('"((x)" + "#tag"');
  });

  it("serializes field schemas in schema order and filters unsafe entries", () => {
    expect(
      serializeFields([
        { field: "prop:status", type: { enum: ["todo", "doing", "done"] } },
        { field: "state", type: "builtin" },
        { field: "prop:owner", type: "text" },
        { field: "prop:bad;key", type: "number" },
        { field: "prop:badEnum", type: { enum: ["ok", "[[nope]]"] } },
        { field: "priority", type: "text" },
        { field: "prop:owner", type: "number" },
      ])
    ).toBe("status=enum:todo,doing,done;state=state;owner=text");
  });

  it("an edit of one column keeps what it did not touch: spacing, unknown types, malformed parts", () => {
    const stored = "junk;first=text; Due Date =text;future=unknown;second=number";
    const authored = parseAuthoredFields(stored);
    const typed = authored.map((spec) => spec.field === "prop:first" ? { ...spec, type: "number" as const } : spec);
    expect(serializeFields(typed, stored)).toBe("junk;first=number; Due Date =text;future=unknown;second=number");
    expect(serializeFields(authored.slice(1), stored)).toBe("junk; Due Date =text;future=unknown;second=number");
    expect(serializeFields(authored.filter((spec) => spec.field !== "prop:Due Date"), stored)).toBe("junk;first=text;future=unknown;second=number");
    expect(serializeFields([...authored].reverse(), stored)).toBe("junk;second=number; Due Date =text;future=unknown;first=text");
    expect(serializeFields([...authored, { field: "prop:new", type: "date" }], stored)).toBe(`${stored};new=date`);
    // A name declared twice reads as its first declaration; the repeat must not bring a removed column back.
    const twice = "a=text;b=text;a=number", [a, b] = parseAuthoredFields(twice);
    expect(serializeFields([b], twice)).toBe("b=text");
    expect(serializeFields([b, a], twice)).toBe("b=text;a=text");
    const only = "a=text;a=number";
    expect(serializeFields(parseAuthoredFields(only).filter(spec => spec.field !== "prop:a"), only)).toBe("");
  });

  it("appends each unread part once, however many follow each other", () => {
    const stored = `${"junk;".repeat(400)}first=text${";junk".repeat(400)}`, fields = parseAuthoredFields(stored);
    const copies = vi.spyOn(Array.prototype, Symbol.iterator);
    const written = serializeFields(fields, stored), copied = copies.mock.calls.length;
    copies.mockRestore();
    expect(written).toBe(stored);
    expect(copied).toBeLessThan(10);
  });

  it("round-trips schemas accepted by parseFields through serializeFields", () => {
    const value = "state=state;owner=text;qty=number;due=date;when=datetime;done=checkbox;labels=list;assignee=ref;status=enum:todo,doing";
    expect(serializeFields(parseFields(value))).toBe(value);
  });
});

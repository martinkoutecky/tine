// Sheet cells write each authored property line and preserve its key spelling.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import * as parser from "../text/parse";
import { resetStore, setBlockProperty, withUndoUnit } from "../document";
import { undo, undoTopTag } from "../document/history";
import { doc, setDoc, type FeedPage, type Node } from "../document/model";
import { setToasts, toasts } from "../toasts";
import { writeField, writeFieldVisibly } from "./fields";

const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null, markDirty: vi.fn() }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : saveFixture.actual?.[key as string],
  has: () => true,
}));

beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await parser.initParser();
});

afterEach(() => {
  resetStore();
  setToasts([]);
  saveFixture.markDirty.mockClear();
  vi.restoreAllMocks();
});

function load(raw: string, format: "md" | "org" = "md") {
  const page: FeedPage = { name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["r"], format, readOnly: false, guide: false };
  const node: Node = { id: "r", raw, collapsed: false, parent: null, page: "Sheet", children: [] };
  setDoc({ byId: { r: node }, pages: [page], feed: ["Sheet"], loaded: true });
}

const errors = () => toasts().filter((t) => t.kind === "error").map((t) => t.message);

describe("writeField on a property column", () => {
  it.each([
    ["Row\nready:: false", "prop:Ready", "yes", "Row\nready:: yes"],
    ["Row\nready:: false", "prop:Ready", "", "Row"],
    ["Row\nReady:: yes\nready:: true", "prop:ready", "false", "Row\nReady:: false\nready:: false"],
    ["Row\nready:: true\nReady:: yes", "prop:Ready", "", "Row"],
    ["Row\na-b:: false", "prop:a_b", "true", "Row\na-b:: true"],
    ["Row\r\nShip_Ped:: true", "prop:ship-ped", "false", "Row\r\nShip_Ped:: false"],
  ])("%j: %s := %j updates every matching line", (raw, field, value, expected) => {
    load(raw);
    const undoBefore = undoTopTag();
    expect(writeField("r", field as `prop:${string}`, value)).toBe(true);
    expect(doc.byId.r.raw).toBe(expected);
    expect(undoTopTag()).not.toBe(undoBefore);
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(1);
    expect(errors()).toEqual([]);
  });

  it("edits, clears and recreates a property under the column label", () => {
    load("Row\nStatus:: open");
    for (const [value, expected] of [["done", "Row\nStatus:: done"], ["", "Row"], ["open", "Row\nstatus:: open"]]) {
      expect(writeFieldVisibly("r", "prop:status", value)).toBe(true);
      expect(doc.byId.r.raw).toBe(expected);
    }
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(3);
    expect(errors()).toEqual([]);
  });

  it.each([
    ["Row\nready:: false", "prop:ready", "true", "Row\nready:: true"],
    ["Row", "prop:Ready", "yes", "Row\nReady:: yes"],
    ["Row\nready:: false", "prop:ready", "", "Row"],
    ["Row\r\nready:: false", "prop:ready", "true", "Row\r\nready:: true"],
  ])("%j: %s := %j writes develop's bytes", (raw, field, value, expected) => {
    load(raw);
    expect(writeFieldVisibly("r", field as `prop:${string}`, value)).toBe(true);
    expect(doc.byId.r.raw).toBe(expected);
    expect(saveFixture.markDirty).toHaveBeenCalledTimes(1);
    expect(errors()).toEqual([]);
  });

  it("does nothing for the shown value and restores all bytes in one undo", () => {
    const raw = "Row\r\nStatus:: a\r\nkeep:: x\r\nstatus:: b";
    load(raw);
    expect(writeFieldVisibly("r", "prop:Status", "b")).toBe(true);
    expect(saveFixture.markDirty).not.toHaveBeenCalled();
    expect(doc.byId.r.raw).toBe(raw);
    writeFieldVisibly("r", "prop:status", "c");
    expect(doc.byId.r.raw).toBe("Row\r\nStatus:: c\r\nkeep:: x\r\nstatus:: c");
    expect(undo()).toBe(true);
    expect(doc.byId.r.raw).toBe(raw);
  });

  it("keeps ID evidence separate even when the editor uses cached window spans", () => {
    const raw = "Row\nid:: I\nStatus:: a\nid:: J\nstatus:: b";
    const cell = (key: string, value: string | null) =>
      parser.editBlock(raw, "md", { kind: "property", key, value, exact: true });
    expect(cell("status", "done")).toBe("Row\nid:: I\nStatus:: done\nid:: J\nstatus:: done");
    expect(cell("status", null)).toBe("Row\nid:: I\nid:: J");
    expect(cell("id", "K")).toBe(raw.replace("id:: I", "id:: K"));
    expect(cell("id", null)).toBe(raw.replace("id:: I\n", ""));
  });

  it("costs one editBlock per cell write", () => {
    const edit = vi.spyOn(parser, "editBlock");
    load("Row\nready:: false");
    writeFieldVisibly("r", "prop:Ready", "yes");
    expect(edit).toHaveBeenCalledTimes(1);
    writeFieldVisibly("r", "prop:ready", "true");
    expect(edit).toHaveBeenCalledTimes(2);
  });

  it.each(["md", "org"] as const)("accepts unchanged values and missing-field clears without saving (%s)", (format) => {
    const raw = format === "md" ? "Row\nready:: yes" : "Row\n:PROPERTIES:\n:ready: yes\n:END:";
    load(raw, format);
    const undoBefore = undoTopTag();
    expect(writeFieldVisibly("r", "prop:ready", "yes")).toBe(true);
    expect(writeFieldVisibly("r", "prop:other", "")).toBe(true);
    expect(doc.byId.r.raw).toBe(raw);
    expect(undoTopTag()).toBe(undoBefore);
    expect(saveFixture.markDirty).not.toHaveBeenCalled();
    expect(errors()).toEqual([]);
  });
});

describe("setBlockProperty (non-cell callers) is unchanged", () => {
  it("still folds ASCII case and removes or rewrites the file's spelling", () => {
    load("Row\ncollapsed:: true");
    expect(setBlockProperty("r", "Collapsed", null)).toBeUndefined();
    expect(doc.byId.r.raw).toBe("Row");
    load("Row\nTine.Resolved:: true");
    setBlockProperty("r", "tine.resolved", null);
    expect(doc.byId.r.raw).toBe("Row");
    load("Row\nOwner:: a");
    setBlockProperty("r", "owner", "b");
    expect(doc.byId.r.raw).toBe("Row\nOwner:: b");
  });

  it("a failed write inside an undo unit keeps develop's history and dirty state", () => {
    // The core adds to an Org drawer only before a whole `:END:` line. On
    // develop the unit completes (the callback returns undefined) and marks
    // nothing dirty; a false result would roll back and mark the page.
    const raw = "#+BEGIN_QUERY\n(and)\n#+END_QUERY\n:PROPERTIES:\n:ready: false\n:END: trailing";
    load(raw, "org");
    const result = withUndoUnit("query:breadcrumbs", ["Sheet"], () => setBlockProperty("r", "tine.breadcrumbs", "false"));
    expect(result).toBeUndefined();
    expect(doc.byId.r.raw).toBe(raw);
    expect(undoTopTag()).toBe("query:breadcrumbs");
    expect(saveFixture.markDirty).not.toHaveBeenCalled();
    expect(errors()).toEqual(["Properties drawer has no parser-owned closer"]);
  });
});

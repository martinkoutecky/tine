import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { readdirSync, readFileSync } from "node:fs";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { facetsOf } from "../text";
import { resetStore, undo } from "../document";
import { type FeedPage, type Node } from "../document/model";
import { doc, setDoc } from "../document/model";
import { setWorkflow } from "../ui";
import { cycleField, fieldIdsForBlocks, fieldLabel, groupKeysForBlock, isFieldId, readField, writeField, writeTagDelta } from "./fields";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  resetStore();
  setWorkflow("todo");
});

function page(roots: string[], opts: Partial<Pick<FeedPage, "format" | "readOnly">> = {}): FeedPage {
  return {
    name: "Sheet",
    kind: "page",
    title: "Sheet",
    preBlock: null,
    roots,
    format: opts.format ?? "md",
    readOnly: opts.readOnly ?? false,
    guide: false, ...pageNow(),
  };
}

function node(id: string, raw: string, parent: string | null = null, children: string[] = []): Node {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function loadRows() {
  setDoc({
    byId: {
      a: node("a", "TODO [#A] Ship #sheets\nSCHEDULED: <2026-07-08 Wed>\nowner:: Martin"),
      b: node("b", "DONE Verify\nDEADLINE: <2026-07-09 Thu>\nestimate:: 2h"),
      c: node("c", "Plain\nowner:: Codex"),
    },
    pages: [page(["a", "b", "c"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

describe("sheet fields", () => {
  it("discovers observed fields in stable facet order", () => {
    loadRows();

    expect(fieldIdsForBlocks(["a", "b", "c"], { includePage: true })).toEqual([
      "state",
      "priority",
      "scheduled",
      "deadline",
      "tags",
      "prop:owner",
      "prop:estimate",
      "page",
    ]);
  });

  it("keeps field (column) order stable when a cell value is edited (GH #216)", () => {
    setDoc({
      byId: { r: node("r", "row\nfirst:: 23\nsecond:: 46\nthird:: 69") },
      pages: [page(["r"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const before = fieldIdsForBlocks(["r"]);
    expect(before).toEqual(["prop:first", "prop:second", "prop:third"]);
    // Editing the middle cell must not reorder the columns.
    expect(writeField("r", "prop:second", "90")).toBe(true);
    expect(readField("r", "prop:second")).toEqual({ text: "90", raw: "90" });
    expect(fieldIdsForBlocks(["r"])).toEqual(before);
  });

  it("reads field values through facets", () => {
    loadRows();

    expect(readField("a", "state")).toEqual({ text: "TODO", raw: "TODO" });
    expect(readField("a", "priority")).toEqual({ text: "[#A]", raw: "A" });
    expect(readField("a", "tags")).toEqual({ text: "#sheets", raw: "sheets", items: ["sheets"] });
    expect(readField("a", "prop:owner")).toEqual({ text: "Martin", raw: "Martin" });
  });

  // GH #1012: a cell or a board column names a day, or no date at all.
  describe.each(["md", "org"] as const)("a Scheduled or Deadline field (%s)", (format) => {
    const written = (raw: string, field: "scheduled" | "deadline", value: string) => {
      setDoc({ byId: { r: node("r", raw) }, pages: [page(["r"], { format })], feed: ["Sheet"], loaded: true });
      expect(writeField("r", field, value)).toBe(true);
      return doc.byId.r.raw;
    };

    it.each([
      ["a date on the first line", "SCHEDULED: <2026-11-21 Sat 09:00 .+1w>", "\nSCHEDULED: <2026-12-01 Tue 09:00 .+1w>"],
      ["a date below the title", "Call\nSCHEDULED: <2026-11-21 Sat 09:00 ++2d>", "Call\nSCHEDULED: <2026-12-01 Tue 09:00 ++2d>"],
      ["a date with neither", "Call\nSCHEDULED: <2026-11-21 Sat>", "Call\nSCHEDULED: <2026-12-01 Tue>"],
      ["no date", "Call", "Call\nSCHEDULED: <2026-12-01 Tue>"],
    ])("another day keeps the time and the repeat of %s", (_name, raw, expected) => {
      expect(written(raw, "scheduled", "2026-12-01")).toBe(expected);
      const deadline = (text: string) => text.replace("SCHEDULED", "DEADLINE");
      expect(written(deadline(raw), "deadline", "2026-12-01")).toBe(deadline(expected));
    });

    // It stays in the title, and the cell's day goes on the line below.
    it.each(["SCHEDULED: <2026-11-21 09:00 .+1w>", "SCHEDULED: <2026-11-21 09:00-10:00>", "DEADLINE: <2026-11-20 Fri> SCHEDULED: <2026-11-21 Sat 09:00-10:00>"])(
      "a day leaves a first-line date the picker did not write: %s", (raw) => {
        expect(written(raw, "scheduled", "2026-12-01")).toBe(`${raw}\nSCHEDULED: <2026-12-01 Tue>`);
      });

    it("a time that is named takes the old one's place", () => {
      expect(written("Call\nSCHEDULED: <2026-11-21 Sat 09:00 .+1w>", "scheduled", "2026-12-01 14:30"))
        .toBe("Call\nSCHEDULED: <2026-12-01 Tue 14:30 .+1w>");
    });

    it("no date clears a date the cell shows, and leaves a title that is only a date", () => {
      expect(written("Call\nSCHEDULED: <2026-11-21 Sat 09:00 .+1w>\nmore", "scheduled", "")).toBe("Call\nmore");
      for (const raw of ["SCHEDULED: <2026-11-21 Sat 09:00 .+1w>", "SCHEDULED: <2026-11-21>\nmore"]) {
        expect(written(raw, "scheduled", "")).toBe(raw);
      }
    });
  });

  it("treats formula fields as read-only derived fields", () => {
    loadRows();

    expect(isFieldId("formula:total")).toBe(true);
    expect(fieldLabel("formula:total")).toBe("total");
    expect(readField("a", "formula:total")).toBeNull();
    expect(writeField("a", "formula:total", "12")).toBe(false);
    expect(doc.byId.a.raw).toContain("owner:: Martin");
  });

  it("groups formula fields into boolean, none, and error buckets", () => {
    setDoc({
      byId: {
        a: node("a", "Big\npoints:: 3"),
        b: node("b", "Small\npoints:: 1"),
        c: node("c", "Missing"),
      },
      pages: [page(["a", "b", "c"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const formulas = new Map([
      ["big", "points > 2"],
      ["maybe", "if(points > 2, null, points)"],
      ["broken", "points + true"],
    ]);
    const now = new Date(2026, 6, 7);

    expect(groupKeysForBlock("a", "formula:big", { formulas, now })).toEqual(["true"]);
    expect(groupKeysForBlock("b", "formula:big", { formulas, now })).toEqual(["false"]);
    expect(groupKeysForBlock("a", "formula:maybe", { formulas, now })).toEqual([null]);
    expect(groupKeysForBlock("c", "formula:broken", { formulas, now })).toEqual(["(error)"]);
  });

  it("writes state through marker machinery and cycles with the configured workflow", () => {
    loadRows();

    expect(writeField("a", "state", "DOING")).toBe(true);
    expect(doc.byId.a.raw.split("\n")[0]).toBe("DOING [#A] Ship #sheets");

    expect(cycleField("a", "state")).toBe(true);
    expect(doc.byId.a.raw.split("\n")[0]).toBe("DONE [#A] Ship #sheets");
  });

  it("writes and removes properties in the canonical position after the first line", () => {
    setDoc({
      byId: {
        a: node("a", "Title\nbody line\nother:: keep"),
      },
      pages: [page(["a"])],
      feed: ["Sheet"],
      loaded: true,
    });

    expect(writeField("a", "prop:owner", "Martin")).toBe(true);
    // The new key lands in the canonical head; the legacy trailing property is
    // NOT hoisted (setBlockProperty never reorders lines it wasn't asked to
    // touch — hoisting body-region lines is a fence hazard).
    expect(doc.byId.a.raw).toBe("Title\nowner:: Martin\nbody line\nother:: keep");

    expect(writeField("a", "prop:owner", "")).toBe(true);
    expect(doc.byId.a.raw).toBe("Title\nbody line\nother:: keep");
  });

  it("writes an Org cell named properties without touching the drawer's delimiters", () => {
    const raw = "Title\n:PROPERTIES:\n:ready: false\n:properties: true\n:END:\nafter";
    setDoc({ byId: { a: node("a", raw) }, pages: [page(["a"], { format: "org" })], feed: ["Sheet"], loaded: true });

    expect(writeField("a", "prop:properties", "false")).toBe(true);
    expect(doc.byId.a.raw).toBe("Title\n:PROPERTIES:\n:ready: false\n:properties: false\n:END:\nafter");
    expect(writeField("a", "prop:properties", "")).toBe(true);
    expect(doc.byId.a.raw).toBe("Title\n:PROPERTIES:\n:ready: false\n:END:\nafter");
  });
});

describe("writeField review fixes", () => {
  it("state cycle writes exactly ONE clock transition (no double timetracking)", () => {
    setDoc({
      byId: { a: node("a", "TODO write the intro") },
      pages: [page(["a"])],
      feed: ["Sheet"],
      loaded: true,
    });
    expect(writeField("a", "state", "DOING")).toBe(true);
    const raw = doc.byId.a.raw;
    expect(raw.startsWith("DOING ")).toBe(true);
    const clocks = (raw.match(/CLOCK:/g) || []).length;
    // cycleMarkerSmart bakes the transition in; setRaw must not add a second.
    expect(clocks).toBeLessThanOrEqual(1);
    expect((raw.match(/:LOGBOOK:/g) || []).length).toBeLessThanOrEqual(1);
  });

  it("refuses to write on a read-only page (org round-trip gate)", () => {
    setDoc({
      byId: { a: node("a", "TODO t") },
      pages: [{ ...page(["a"]), readOnly: true }],
      feed: ["Sheet"],
      loaded: true,
    });
    const before = doc.byId.a.raw;
    expect(writeField("a", "state", "DOING")).toBe(false);
    expect(writeField("a", "prop:x", "1")).toBe(false);
    expect(doc.byId.a.raw).toBe(before);
  });
});

describe("writeTagDelta", () => {
  function loadOne(raw: string, opts: Partial<Pick<FeedPage, "format" | "readOnly">> = {}) {
    setDoc({
      byId: { a: node("a", raw) },
      pages: [page(["a"], opts)],
      feed: ["Sheet"],
      loaded: true,
    });
  }

  it("adds simple and multi-word tags at the end of the first line", () => {
    loadOne("Title");
    expect(writeTagDelta("a", { add: "alpha" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Title #alpha");

    loadOne("Title\nbody");
    expect(writeTagDelta("a", { add: "multi word" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Title #[[multi word]]\nbody");
  });

  it("keeps the punctuation and the line end around a changed tag", () => {
    loadOne("Start #a/b, end");
    expect(writeTagDelta("a", { remove: "a/b", add: "next" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Start, end #next");

    loadOne("First\r\nsecond");
    expect(writeTagDelta("a", { add: "next" })).toBe(true);
    expect(doc.byId.a.raw).toBe("First #next\r\nsecond");
  });

  it.each([
    ["Start #a, end", "Start, end"],
    ["TODO Start #a, end", "TODO Start, end"],
    ["TODO #a: buy milk", "TODO : buy milk"],
    ["DONE #a.", "DONE ."],
    ["## #a: title", "## : title"],
    ["TODO [#A] #a: call", "TODO [#A] : call"],
    ["http://x.org #a, b", "http://x.org , b"],
    ["see http://x.org/p #a. Then", "see http://x.org/p . Then"],
    ["#c #a, b", "#c, b"],
    ["Start #a, end\n## x\nk:: v", "Start, end\n## x\nk:: v"],
    ["www.x.org #a, b", "www.x.org, b"],
    ["[x](http://x.org) #a, b", "[x](http://x.org) , b"],
    ["mailto:me@x.org #a, b", "mailto:me@x.org, b"],
  ])("removing #a from %j leaves what stands before it as it reads", (raw, expected) => {
    loadOne(raw);
    const { marker, priority, headingLevel, properties } = facetsOf(raw, "md"), keys = properties.map(([key]) => key);
    expect(writeTagDelta("a", { remove: "a" })).toBe(true);
    expect(doc.byId.a.raw).toBe(expected);
    expect(facetsOf(expected, "md")).toMatchObject({ marker, priority, headingLevel });
    expect(facetsOf(expected, "md").properties.map(([key]) => key)).toEqual(keys);
  });

  it("does not rewrite when the tag already exists case-insensitively", () => {
    loadOne("Title #Alpha");
    expect(writeTagDelta("a", { add: "alpha" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Title #Alpha");
  });

  it("appends with exactly one separator after trimming first-line trailing spaces", () => {
    loadOne("Title   \nbody");
    expect(writeTagDelta("a", { add: "alpha" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Title #alpha\nbody");
  });

  it("removes first-line tags at the start, middle, and end with whitespace normalization", () => {
    loadOne("#alpha Start");
    expect(writeTagDelta("a", { remove: "alpha" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Start");

    loadOne("Start  #alpha  end");
    expect(writeTagDelta("a", { remove: "alpha" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Start end");

    loadOne("Start #alpha  ");
    expect(writeTagDelta("a", { remove: "alpha" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Start");
  });

  it("removes every first-line occurrence of a duplicated tag", () => {
    // review finding: a single cut returned true with the tag still present
    loadOne("#a foo #a bar");
    expect(writeTagDelta("a", { remove: "a" })).toBe(true);
    expect(doc.byId.a.raw).toBe("foo bar");

    loadOne("x #b #[[b]] y");
    expect(writeTagDelta("a", { remove: "b" })).toBe(true);
    expect(doc.byId.a.raw).toBe("x y");
  });

  it("refuses to remove a tag that exists only below the first line", () => {
    loadOne("Title\nBody #alpha");
    expect(writeTagDelta("a", { remove: "alpha" })).toBe(false);
    expect(doc.byId.a.raw).toBe("Title\nBody #alpha");
  });

  it("leaves a code-span lookalike untouched", () => {
    loadOne("Title `#alpha`");
    expect(writeTagDelta("a", { remove: "alpha" })).toBe(false);
    expect(doc.byId.a.raw).toBe("Title `#alpha`");
  });

  it("refuses org-format write-back", () => {
    loadOne("Title :alpha:", { format: "org" });
    expect(writeTagDelta("a", { remove: "alpha" })).toBe(false);
    expect(writeTagDelta("a", { add: "beta" })).toBe(false);
    expect(doc.byId.a.raw).toBe("Title :alpha:");
  });

  it("moves by removing then adding as one undoable gesture", () => {
    loadOne("Read #old");
    const before = doc.byId.a.raw;

    expect(writeTagDelta("a", { remove: "old", add: "new" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Read #new");

    undo();
    expect(doc.byId.a.raw).toBe(before);
  });

  it.each([
    ["#old", { remove: "old" }, ""],
    ["#old\nCall Bob", { remove: "old" }, "\nCall Bob"],
    ["<div>x</div> #old\nbody", { remove: "old" }, "<div>x</div>\nbody"],
    ["<div>x</div>", { add: "new" }, "<div>x</div> #new"],
    // Dates above the title follow it.
    ["\nSCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu>", { add: "new" }, "#new\nSCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu>"],
    ["\nDEADLINE: <2026-12-31 Thu> SCHEDULED: <2026-12-24 Thu>\nbody", { add: "new" }, "body #new\nDEADLINE: <2026-12-31 Thu> SCHEDULED: <2026-12-24 Thu>"],
    ["#old\nsee #old notes", { remove: "old", add: "Old" }, "\nsee #old notes"],
  ])("still writes %j, where the text only loses or gains the tag", (raw, delta, expected) => {
    loadOne(raw);
    expect(writeTagDelta("a", delta)).toBe(true);
    expect(doc.byId.a.raw).toBe(expected);
  });

  it.each([
    ["TODO #old\nbody", { remove: "old" }],
    ["DONE\nCall Bob", { add: "new" }],
    ["> quoted", { add: "new" }],
    // Dates alone on the first line are the title: a tag there would make them the block's (GH #1012).
    ["SCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu>", { add: "new" }],
    ["DEADLINE: <2026-12-31 Thu> SCHEDULED: <2026-12-24 Thu>\nbody", { add: "new" }],
    ["#old\nTODO Call Bob", { remove: "old" }],
  ])("refuses %j, where a task would appear or vanish or the tag would not read as one", (raw, delta) => {
    loadOne(raw);
    expect(writeTagDelta("a", delta)).toBe(false);
    expect(doc.byId.a.raw).toBe(raw);
  });

  it("removes both bare and bracketed source forms", () => {
    loadOne("Read #tag");
    expect(writeTagDelta("a", { remove: "tag" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Read");

    loadOne("Read #[[tag]]");
    expect(writeTagDelta("a", { remove: "tag" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Read");
  });
});

describe("cell edits report refusal (I-9)", () => {
  function silentWrites(files: string[], read: (path: string) => string) {
    return files.map(file => file.replaceAll("\\", "/"))
      .filter(file => /\.tsx?$/.test(file) && !/\.test\./.test(file) && file !== "sheet/fields.ts")
      .filter(file => /\bwriteField\b/.test(read(file)));
  }

  it("no component calls the silent writeField: user-driven cell writes go through writeFieldVisibly", () => {
    const offenders = silentWrites(readdirSync("src", { recursive: true, encoding: "utf8" }),
      file => readFileSync(`src/${file}`, "utf8"));
    expect(offenders, "I-9: a refused cell write must be shown; use writeFieldVisibly (src/sheet/fields.ts), see SheetTable's FieldCell.commit").toEqual([]);
  });

  it.each(["render/nested/Cell.tsx", "future/actions/edit.ts"])("rejects a silent write in %s", file => {
    expect(silentWrites([file], () => 'writeField(id, field, "value")')).toEqual([file]);
  });
});

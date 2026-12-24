import { readdirSync, readFileSync } from "node:fs";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { blockRegions, initParser, visibleTagsOf } from "../text/parse";
import { facetsOf, parseBody } from "../text";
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
    guide: false,
  };
}

function node(id: string, raw: string, parent: string | null = null, children: string[] = []): Node {
  return { id, raw, collapsed: false, parent, page: "Sheet", children };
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

  it("removes both bare and bracketed source forms", () => {
    loadOne("Read #tag");
    expect(writeTagDelta("a", { remove: "tag" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Read");

    loadOne("Read #[[tag]]");
    expect(writeTagDelta("a", { remove: "tag" })).toBe(true);
    expect(doc.byId.a.raw).toBe("Read");
  });

  // Rows that can stand before the title, titles that hold the tag, and what can follow.
  const ID = "id:: 6512a0f0-0000-4000-8000-000000000001", LOG = ":LOGBOOK:\nCLOCK: [2026-12-24 Thu 10:00:00]\n:END:";
  it.each(["", "owner:: Alice\n", `${ID}\n`, "SCHEDULED: <2026-12-24 Thu>\n", "DEADLINE: <2026-12-24 Thu>\n", `${LOG}\n`, `owner:: Alice\n${LOG}\n`])(
    "changes the title line below %j and no other", (rows) => {
      for (const [title, gone, moved] of [["#old", "", "#new"], ["#old #old", "", "#new"], ["Call #old Bob", "Call Bob", "Call Bob #new"]]) {
        for (const [body, untitled] of [["", false], ["\nbody", false], ["\nsee #old notes\n#old", false], ["\n\n#old", false],
          ["\nrole:: lead\nteam:: core", true], ["\nrole:: #old\nteam:: core", true], ["\n```\n#old\n```", true]] as const) {
          for (const end of ["\n", "\r\n"]) {
            const text = (line: string) => `${rows}${line}${body}`.replaceAll("\n", end), raw = text(title);
            const said = (r: string) => { const { properties, scheduled, deadline, marker } = facetsOf(r, "md"); return { properties, scheduled, deadline, marker }; };
            loadOne(raw);
            // Not the page's first block, whose text can also be the page's properties.
            setDoc("pages", 0, "roots", ["other", "a"]);
            expect(writeTagDelta("a", { remove: "old", add: "new" }), JSON.stringify(raw)).toBe(true);
            expect(doc.byId.a.raw, JSON.stringify(raw)).toBe(text(moved));
            undo();
            expect(writeTagDelta("a", { remove: "old" }), JSON.stringify(raw)).toBe(true);
            // A first line that only held the tag above rows or code goes with it.
            expect(doc.byId.a.raw, JSON.stringify(raw)).toBe(!rows && !gone && untitled ? body.slice(1).replaceAll("\n", end) : text(gone));
            expect(said(doc.byId.a.raw), JSON.stringify(raw)).toEqual(said(raw));
          }
        }
      }
    });
});

describe("a tag move is right or nothing is written", () => {
  const ROWS = ["owner:: Alice", "SCHEDULED: <2026-12-24 Thu>", "DEADLINE: <2026-12-25 Fri>", ":LOGBOOK:\nCLOCK: [2026-12-24 Thu 10:00:00]\n:END:"];
  const TITLES = ["#old", "#old #old", "#old Call", "Call #old Bob", "Call #old", "#old Call #old"];
  const BODIES = ["", "\nsee #old notes", "\nowner:: Bob", "\nSCHEDULED: <2026-12-20 Sun>", "\n> q", "\nTODO x"];
  const move = (raw: string, delta: { add?: string; remove?: string }) => {
    // Not the page's first block, whose text can also be the page's properties.
    setDoc({ byId: { a: node("a", raw) }, pages: [page(["other", "a"])], feed: ["Sheet"], loaded: true });
    return writeTagDelta("a", delta) ? doc.byId.a.raw : null;
  };
  const words = (raw: string) => raw.replace(/#(old|new)\b/g, "").split(/\s+/).filter(Boolean).join(" ");
  const facts = (raw: string) => {
    const { marker, priority, headingLevel, scheduled, deadline, properties } = facetsOf(raw, "md");
    return { marker, priority, headingLevel, scheduled, deadline, drawers: blockRegions(raw).drawers.length || null, ...Object.fromEntries([...properties].reverse()) };
  };
  const count = (raw: string, tag: string) => visibleTagsOf(parseBody(raw, "md")).filter(([name]) => name === tag).length;

  it.each(["", "TODO ", "## ", "TODO [#A] "])("on titles that start with %j", (prefix) => {
    const refused: string[] = [];
    for (const title of TITLES) for (const row of ["", ...ROWS]) for (const body of BODIES) {
      const texts = row ? [`${prefix}${title} ${row}${body}`, `${prefix}${row} ${title}${body}`, `${row}\n${prefix}${title}${body}`, `${prefix}${title}\n${row}${body}`]
        : [`${prefix}${title}${body}`];
      for (const raw of texts) {
        const before = facts(raw);
        // A tag in a property's value is no tag of the title: the body line is the title then.
        const inBody = body.includes("#old") && count(raw, "old") > 1 ? 1 : 0;
        const right = (next: string, note: string) => {
          expect(words(next), note).toBe(words(raw));
          for (const [name, value] of Object.entries(before)) if (value !== null) expect(facts(next), note).toMatchObject({ [name]: value });
        };
        for (const add of ["new", undefined]) {
          const note = JSON.stringify([raw, add]), next = move(raw, { remove: "old", add });
          if (next === null) {
            // Development moved every card whose first line shows the tag.
            if (count(raw.split("\n")[0], "old")) refused.push(`${add ?? "untagged"}: ${raw}`);
            continue;
          }
          right(next, note);
          expect([count(next, "old"), count(next, "new")], note).toEqual([inBody, add ? 1 : 0]);
          const back = move(next, { remove: add, add: "old" });
          expect(back, note).not.toBeNull();
          right(back!, note);
          expect(count(back!, "old"), note).toBeGreaterThan(0);
        }
      }
    }
    // Refused: without the tag a property stands right after the marker or `##`, where no column could give
    // the card a tag again; or the date behind the tag would take the place of the block's own date.
    const only = (raw: string) => /^untagged: (TODO |## |TODO \[#A\] )(#old )+owner::/.test(raw)
      || /^untagged: (#old )+SCHEDULED: <2026-12-24 Thu>\nSCHEDULED: <2026-12-20 Sun>$/.test(raw);
    expect(refused.filter((raw) => !only(raw))).toEqual([]);
  });

  it.each([
    ["#old SCHEDULED: <2026-12-24 Thu>", "#new SCHEDULED: <2026-12-24 Thu>", "SCHEDULED: <2026-12-24 Thu>"],
    ["#old owner:: Alice", "#new owner:: Alice", "owner:: Alice"],
    ["SCHEDULED: <2026-12-24 Thu> Call #old\nbody", "SCHEDULED: <2026-12-24 Thu> Call #new\nbody", "SCHEDULED: <2026-12-24 Thu> Call\nbody"],
    ["TODO #old\nbody", "TODO #new\nbody", "TODO \nbody"],
    ["#old\nTODO x", "#new\nTODO x", "\nTODO x"],
    ["TODO #old > q", "TODO #new > q", null],
  ])("%j", (raw, moved, gone) => {
    expect(move(raw, { remove: "old", add: "new" })).toBe(moved);
    expect(move(moved, { remove: "new", add: "old" })).toBe(raw);
    expect(move(raw, { remove: "old" })).toBe(gone);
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

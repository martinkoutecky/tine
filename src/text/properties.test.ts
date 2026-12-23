import { describe, it, expect } from "vitest";
import { page_header_json } from "../interface/wasm/lsdoc_wasm.js";
import { caretInFence } from "./fences";
import {
  multilineExitTrim,
  SHEET_CELL_HIDE,
  joinProps,
  readPropertyValue,
  splitProps,
  BUILTIN_HIDE,
  rawOffsetToVisibleOffset,
  isPageHeaderPropertiesOnly,
  splitPagePreamble,
  pagePartsWithProperty,
  pagePropertyEntries,
  HIDE_ALL,
  isEditablePropertyKey,
} from "./properties";

/** Page-property upsert as production delivers it (`setPageProperty`):
 * `pagePartsWithProperty`; "" there is null (no nonblank content) here. */
const upsertPropertyLine = (block: string | null, key: string, value: string | null): string | null =>
  (pagePartsWithProperty([block ?? ""], "md", key, value) as string[])[0] || null;

describe("canonical Markdown page-header grammar (GH #163)", () => {
  it("accepts Unicode/plugin keys; a blank line ends the header (OG's first property node)", () => {
    expect(JSON.parse(page_header_json("klíč:: hodnota")).entries[0].line).toBe(0);
    expect(pagePropertyEntries("klíč:: hodnota", "md")).toEqual([{ key: "klíč", value: "hodnota" }]);
    expect(pagePropertyEntries("e\u0301/plugin.key:: value", "md").map((e) => e.key)).toEqual(["e\u0301/plugin.key"]);
    expect(isPageHeaderPropertiesOnly("alias:: book\nklíč:: hodnota")).toBe(true);
    expect(isPageHeaderPropertiesOnly("alias:: book\n\nklíč:: hodnota")).toBe(false);
    expect(splitPagePreamble("alias:: book\n\nklíč:: hodnota\n\nIntro")).toEqual({
      properties: "alias:: book",
      content: "klíč:: hodnota\n\nIntro",
      remainder: "\n\nklíč:: hodnota\n\nIntro",
    });
  });

  // Martin 2026-10-01: the page header follows the parser. lsdoc accepts a nonempty value only after
  // `:: `, so `key::value` (once pinned here for `e\u0301/plugin.key`) is not a header property, as
  // in block lines since OG-P12. An empty `key::` is accepted.
  it("follows the parser for the separating space (no-space key::value is prose)", () => {
    expect(pagePropertyEntries("e\u0301/plugin.key::value", "md")).toEqual([]);
    expect(isPageHeaderPropertiesOnly("alias:: x\nplugin::value")).toBe(false);
    // Text before the property node makes the whole pre-block opening text (named difference: OG
    // reads `alias` here), so no line is hidden (REG-CM-HEADER-TEXT-HIDDEN).
    expect(pagePropertyEntries("plugin::value\nalias:: x", "md")).toEqual([]);
    expect(splitPagePreamble("plugin::value\nalias:: x")).toEqual({
      properties: null, content: "plugin::value\nalias:: x", remainder: "plugin::value\nalias:: x",
    });
    expect(pagePropertyEntries("empty::\nalias:: x", "md").map((e) => [e.key, e.value])).toEqual([["empty", ""], ["alias", "x"]]);
  });

  it("rejects headings, prose, fences and trailing blanks; an indented property is one (OG)", () => {
    for (const raw of ["#alias:: x", "alias key:: x", "```\na:: b\n```", "alias:: x\nprose", "alias:: x\n"]) {
      expect(isPageHeaderPropertiesOnly(raw), raw).toBe(false);
    }
    expect(isPageHeaderPropertiesOnly(" alias:: x")).toBe(true);
  });
});

describe("multilineExitTrim — Enter on a trailing blank line exits a code/calc block", () => {
  it("fenced: exits only on the blank last content line and keeps the closing fence", () => {
    expect(multilineExitTrim("```js\ncode\n\n```", 11, "fence")).toBe("```js\ncode\n```");
    expect(multilineExitTrim("```js\na\n\nb\n```", 8, "fence")).toBeNull();
    expect(multilineExitTrim("```js\ncode\n```", 8, "fence")).toBeNull();
  });

  it("calc: exits only on a trailing blank line", () => {
    expect(multilineExitTrim("1+1\n2+2\n", 8, "calc")).toBe("1+1\n2+2");
    expect(multilineExitTrim("1+1\n\n2+2", 4, "calc")).toBeNull();
  });

  it("never exits from the first blank line", () => {
    expect(multilineExitTrim("\ncode", 0, "calc")).toBeNull();
    expect(multilineExitTrim("\n```", 0, "fence")).toBeNull();
  });
});

describe("sheet-cell property splitting", () => {
  it("hides built-in and tine properties while preserving them byte-exactly on join", () => {
    const raw = "Body line\ntine.view:: grid\nid:: abc-123";

    const split = splitProps(raw, SHEET_CELL_HIDE);

    expect(split.visible).toBe("Body line");
    expect(split.hidden).toBe("tine.view:: grid\nid:: abc-123");
    expect(joinProps("Changed body", split.hidden)).toBe("Changed body\ntine.view:: grid\nid:: abc-123");
  });
});

describe("property line helpers", () => {
  it("updates and removes Unicode keys admitted by the page header", () => {
    expect(upsertPropertyLine("klíč:: old\ntags:: x", "klíč", "new")).toBe("klíč:: new\ntags:: x");
    expect(upsertPropertyLine("e\u0301/key:: old", "e\u0301/key", null)).toBeNull();
    expect(readPropertyValue("klíč:: new", "klíč")).toBe("new");
  });

  it("round-trips Org page directives without changing unrelated preamble text", () => {
    const old = "#+TITLE: Book\n#+STATUS: old\nIntro";
    const [updated] = pagePartsWithProperty([old], "org", "status", "new") as string[];
    // A set writes the value only; the key keeps the file's spelling (W1e, r7).
    expect(updated).toBe("#+TITLE: Book\n#+STATUS: new\nIntro");
    expect(pagePropertyEntries(updated, "org").map((e) => [e.key, e.value])).toEqual([["title", "Book"], ["status", "new"]]);
    expect(pagePartsWithProperty([updated], "org", "status", null)).toEqual(["#+TITLE: Book\nIntro"]);
    expect(pagePartsWithProperty([""], "org", "tags", "x")).toEqual(["#+tags: x"]);
    // A key or value the shared edit refuses is answered as refused instead of throwing (GH #839).
    expect(pagePartsWithProperty(["tags:: a"], "md", "bad:key", "x")).toBe(false);
    expect(pagePartsWithProperty(["tags:: a"], "md", "tags", "two\nlines")).toBe(false);
  });
  it("reads a value case-insensitively", () => {
    expect(readPropertyValue("alias:: Foo, Bar\npublic:: true", "alias")).toBe("Foo, Bar");
    expect(readPropertyValue("Alias:: Foo", "alias")).toBe("Foo");
    expect(readPropertyValue("public:: true", "missing")).toBe(null);
    expect(readPropertyValue(null, "alias")).toBe(null);
  });

  it("adds a new property", () => {
    expect(upsertPropertyLine(null, "alias", "Foo")).toBe("alias:: Foo");
    expect(upsertPropertyLine("tags:: x", "alias", "Foo")).toBe("alias:: Foo\ntags:: x");
  });

  it("replaces an existing property in place and preserves siblings", () => {
    expect(upsertPropertyLine("alias:: Old\ntags:: x", "alias", "New")).toBe("alias:: New\ntags:: x");
  });

  it("removes a property when value is null/empty, returning null if none remain", () => {
    expect(upsertPropertyLine("alias:: Foo", "alias", null)).toBe(null);
    expect(upsertPropertyLine("alias:: Foo", "alias", "  ")).toBe(null);
    expect(upsertPropertyLine("alias:: Foo\ntags:: x", "alias", null)).toBe("tags:: x");
  });

  it("trims the value while preserving blank separators", () => {
    // The new line joins the header below the leading blank lines: above them, the blank
    // line would end the header and turn `tags` into opening text (Logseq's rule).
    expect(upsertPropertyLine("\n\ntags:: x\n\n", "alias", "  Foo  ")).toBe("\n\nalias:: Foo\ntags:: x\n\n");
  });

  it("preserves the issue-163 page-property layout byte-for-byte outside the edited line", () => {
    const before = [
      "alias:: Test Record",
      "ai-prompt:: [[Prompt-Test]]",
      "usage-frequency:: [[Frequency-High]]",
      "",
      "page-level:: [[Level-Two]]",
      "layout:: [[Layout-Top-Collapsed]]",
      "component-state:: [[Component-Wide]]",
      "",
      "timestamp:: 20250707092601",
      "observation-target:: [[Object-Test-Page]]",
      "external-impact::",
      "--:: --",
      "methods:: [[Method-A]] [[Method-B]]",
      "key-conclusion:: [[Conclusion-A]] [[Conclusion-B]]",
    ].join("\n");
    const expected = before.replace("alias:: Test Record", "alias:: Updated Record");

    expect(upsertPropertyLine(before, "alias", "Updated Record")).toBe(expected);
  });
});

describe("caretInFence", () => {
  it("is false before the opening fence", () => {
    const raw = "before\n```ts\nconst x = 1;\n```\nafter";
    expect(caretInFence(raw, raw.indexOf("before"))).toBe(false);
  });

  it("is true on a line inside the fence", () => {
    const raw = "before\n```ts\nconst x = 1;\n```\nafter";
    expect(caretInFence(raw, raw.indexOf("const"))).toBe(true);
  });

  it("is false after the closing fence", () => {
    const raw = "before\n```ts\nconst x = 1;\n```\nafter";
    expect(caretInFence(raw, raw.indexOf("after"))).toBe(false);
  });

  it("is true inside an unterminated fence", () => {
    const raw = "before\n```\nconst x = 1;";
    expect(caretInFence(raw, raw.indexOf("const"))).toBe(true);
  });

  it("hides properties accepted after mldoc's shorter backtick close", () => {
    const raw = "````text\nalpha\n```\nid:: literal-code\n````\nid:: real-id";
    // The parser's literal ends at the shorter close (Martin 2026-10-01: fences
    // follow mldoc, not CommonMark), so the property after it is not code.
    expect(caretInFence(raw, raw.indexOf("literal-code"))).toBe(false);
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE);
    // mldoc 1.5.9 emits two Property_Drawer nodes after the shorter Src close.
    expect(visible).toBe("````text\nalpha\n```\n````");
    expect(hidden).toBe("id:: literal-code\nid:: real-id");
  });

  it("hides properties accepted after mldoc's shorter tilde close", () => {
    const raw = "~~~~text\n~~~\ncollapsed:: literal-code\n~~~~\ncollapsed:: true";
    expect(caretInFence(raw, raw.indexOf("literal-code"))).toBe(false);
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE);
    // mldoc 1.5.9 emits both collapsed properties outside Src.
    expect(visible).toBe("~~~~text\n~~~\n~~~~");
    expect(hidden).toBe("collapsed:: literal-code\ncollapsed:: true");
  });
});

// GH #37: org block-property drawers (`:PROPERTIES:`/`:id:`/`:END:`) must be
// hidden from the editor like markdown `id::`, and round-trip losslessly.
describe("org :PROPERTIES: drawer hiding (GH #37)", () => {
  it("hides an id-only drawer entirely (wrapper + line)", () => {
    const raw = "TODO Task\n:PROPERTIES:\n:id: abc-123\n:END:";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible).toBe("TODO Task");
    expect(hidden).toBe(":id: abc-123");
  });

  it("round-trips an id-only drawer back to canonical position", () => {
    const raw = "TODO Task\n:PROPERTIES:\n:id: abc-123\n:END:";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(joinProps(visible, hidden, "org")).toBe(raw);
  });

  it("keeps the drawer + user props visible, hiding only the built-in id line", () => {
    const raw = "Title\n:PROPERTIES:\n:owner: martin\n:id: u1\n:END:\nbody";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible).toBe("Title\n:PROPERTIES:\n:owner: martin\n:END:\nbody");
    expect(hidden).toBe(":id: u1");
    expect(joinProps(visible, hidden, "org")).toBe(
      "Title\n:PROPERTIES:\n:owner: martin\n:id: u1\n:END:\nbody"
    );
  });

  it("groups a freshly reattached drawer after SCHEDULED/DEADLINE planning lines", () => {
    const raw = "TODO Task\nSCHEDULED: <2026-07-07 Tue>\n:PROPERTIES:\n:id: x\n:END:\nbody";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible).toBe("TODO Task\nSCHEDULED: <2026-07-07 Tue>\nbody");
    expect(joinProps(visible, hidden, "org")).toBe(raw);
  });

  it("leaves a block with no drawer untouched", () => {
    const raw = "just some text\nsecond line";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible).toBe(raw);
    expect(hidden).toBe("");
    expect(joinProps(visible, hidden, "org")).toBe(raw);
  });

  it("keeps a body drawer and its id lookalike visible", () => {
    const raw = "Title\nBody\n:PROPERTIES:\n:id: body-id\n:END:";
    const split = splitProps(raw, BUILTIN_HIDE, "org");
    expect(split.visible, "Org drawer rule: splitProps must leave the body drawer exemplar visible").toBe(raw);
    expect(split.hidden).toBe("");
  });

  it("does NOT treat a stray md `key::` line in an org block as metadata", () => {
    const raw = "Title\ncollapsed:: true";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible).toBe(raw);
    expect(hidden).toBe("");
  });

  it("hides a :LOGBOOK: drawer and rejoins it outside the property drawer (GH #741)", () => {
    const raw = "DONE Ship\n:LOGBOOK:\nCLOCK: [2026-07-07 Tue 09:00]\n:END:";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible).toBe("DONE Ship");
    expect(joinProps(visible, hidden, "org")).toBe(raw);
  });
});

describe("markdown property hiding is unchanged (regression)", () => {
  it("still hides md id:: and appends on reattach", () => {
    const raw = "Task\nid:: abc";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE);
    expect(visible).toBe("Task");
    expect(hidden).toBe("id:: abc");
    expect(joinProps(visible, hidden)).toBe(raw);
  });

  it("md default does not touch a `:PROPERTIES:` block (treated as content)", () => {
    const raw = "Task\n:PROPERTIES:\n:id: x\n:END:";
    const { visible } = splitProps(raw, BUILTIN_HIDE); // format defaults to md
    expect(visible).toBe(raw);
  });
});

describe("org caret mapping across a hidden drawer", () => {
  it("maps a raw offset in the body below a hidden drawer into visible space", () => {
    const raw = "Title\n:PROPERTIES:\n:id: x\n:END:\nbody";
    const rawOff = raw.indexOf("body");
    const visOff = rawOffsetToVisibleOffset(raw, rawOff, BUILTIN_HIDE, "org");
    const { visible } = splitProps(raw, BUILTIN_HIDE, "org");
    expect(visible.slice(visOff)).toBe("body");
  });

  it("maps an offset inside the hidden drawer to the drawer's edit point", () => {
    const raw = "Title\n:PROPERTIES:\n:id: x\n:END:\nbody";
    const insideDrawer = raw.indexOf(":id:") + 2;
    const visOff = rawOffsetToVisibleOffset(raw, insideDrawer, BUILTIN_HIDE, "org");
    expect(visOff).toBe("Title".length);
  });
});

// GH #164 (og 14 Q5): the classifier and the add-row validator ask the same
// Unicode key class as the matcher that later has to find the key again.
describe("non-ASCII property keys (GH #164)", () => {
  it("hides a non-ASCII-keyed property line like any other, reversibly", () => {
    const raw = "Body line\nklíč:: hodnota";
    const { visible, hidden } = splitProps(raw, HIDE_ALL);
    expect(visible).toBe("Body line");
    expect(hidden).toBe("klíč:: hodnota");
    expect(joinProps(visible, hidden)).toBe(raw);
  });

  it("the panel writes only keys every Tine reader finds again (full list: editablePropertyKeys.test.ts)", () => {
    for (const ok of ["status", "my-key", "a_1", "klíč", "日本", "a/b", "a.b"]) expect(isEditablePropertyKey(ok), ok).toBe(true);
    for (const bad of ["", "a b", "a::b", "a:b", "#tag", "k\nv"]) expect(isEditablePropertyKey(bad), bad).toBe(false);
  });
});

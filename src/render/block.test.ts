import { describe, expect, it, vi } from "vitest";
import { authoredBlockExcerpt, authoredPreviewExcerpt, crumbLineLabel, firstBlockSourceLine, isPropertyLine, isRenderHiddenProp, pageProperties, visibleBody } from "./block";
import { HIDE_ALL } from "../text";
import { page_alias_spellings } from "../interface/wasm/lsdoc_wasm.js";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";
import { blockRegions } from "../text/parse";
import type { Format } from "../types";

// The page header's alias list is the store's answer (census Q7): the wasm
// build of tine-text `page_header::page_alias_spellings`, sorted, one spelling
// per page identity.
const aliasNames = (text: string | null, format?: Format) => page_alias_spellings(text ?? undefined, undefined, format === "org");

describe("block-ref picker label", () => {
  it("skips an Org property drawer, whose lines no `key:: value` regex recognises", () => {
    expect(firstBlockSourceLine(":PROPERTIES:\n:ID: abc\n:END:\nTitle line", "org", HIDE_ALL)).toBe("Title line");
  });
  it("skips Markdown property lines", () => {
    expect(firstBlockSourceLine("alias:: x\nText", "md", HIDE_ALL)).toBe("Text");
  });
});

describe("visibleBody (body text for labels / reference render)", () => {
  it("reuses the parsed task header when reading authored body lines", () => {
    const raw = "TODO [#A] **Draft** [[Report]]\nowner:: Ada\nFollow up";
    expect(blockRegions(raw, "md").header.marker).toBe("TODO");
    const readHeader = vi.spyOn(wasm, "header_tokens_json");
    const parse = vi.spyOn(wasm, "parse_block_bundle_json");
    try {
      expect(visibleBody(raw, "md")).toEqual(["**Draft** [[Report]]", "Follow up"]);
      expect(crumbLineLabel(raw, "md")).toBe("**Draft** [[Report]]");
      expect(parse).not.toHaveBeenCalled();
      expect(readHeader).not.toHaveBeenCalled();
    } finally {
      parse.mockRestore();
      readHeader.mockRestore();
    }
  });
  it("uses whole-block task recognition before extracting the first visible line", () => {
    expect(visibleBody("\n\nTODO buy milk", "md")).toEqual(["buy milk"]);
    expect(visibleBody("TODO\nmore detail", "md")).toEqual(["TODO", "more detail"]);
    expect(visibleBody("TODO TODO buy milk", "md")).toEqual(["TODO buy milk"]);
    expect(visibleBody("id:: example\nTODO buy milk", "md")).toEqual(["TODO buy milk"]);
  });
  it("drops real property lines but keeps a fenced key:: as code content", () => {
    const body = visibleBody("title:: Real\n```\nlang:: rust\nlet x = 1;\n```\nfoo:: bar", "md").join("\n");
    expect(body).not.toContain("title:: Real"); // real block property → not body text
    expect(body).not.toContain("foo:: bar");
    expect(body).toContain("lang:: rust"); // fenced → stays as code content
  });
});

it.each<[string, Format, string]>([
  ["Ordinary **bold** [[Some page]]", "md", "Ordinary **bold** [[Some page]]"],
  ["status:: open\nBody after the property", "md", "Body after the property"],
  ["status:: open\npriority:: high", "md", "…"],
  ["", "md", "…"],
  ["\nAfter a blank line", "md", "After a blank line"],
  ["## Heading text", "md", "Heading text"],
  ["TODO Task text\nSCHEDULED: <2026-12-07 Mon>", "md", "Task text"],
  ["Note:: see [[Foo]]\n:PROPERTIES:\n:key: value\n:END:", "org", "Note:: see [[Foo]]"],
  ["```js\nlet x = 1;\n```", "md", "```js"],
  [`${"long ".repeat(60)}line  \nsecond line`, "md", `${"long ".repeat(60)}line  `],
  ["   ", "md", "…"],
])("crumbLineLabel(%j, %s) is %j", (raw, format, label) => expect(crumbLineLabel(raw, format)).toBe(label));

describe("aliasNames", () => {
  it("parses a comma-separated alias:: line", () => {
    expect(aliasNames("alias:: Foo, Bar Baz, qux")).toEqual(["Bar Baz", "Foo", "qux"]);
  });
  it("is case-insensitive on the key and ignores other properties", () => {
    expect(aliasNames("tags:: x\nAlias:: Foo\npublic:: true")).toEqual(["Foo"]);
  });
  it("returns [] for no alias / empty / null", () => {
    expect(aliasNames("tags:: x")).toEqual([]);
    expect(aliasNames("")).toEqual([]);
    expect(aliasNames(null)).toEqual([]);
    expect(aliasNames("alias:: , ,")).toEqual([]);
  });
  it("reads org #+ALIAS: / :alias: drawer", () => {
    expect(aliasNames("#+TITLE: P\n#+ALIAS: foo, bar", "org")).toEqual(["bar", "foo"]);
    expect(aliasNames(":PROPERTIES:\n:alias: baz\n:END:", "org")).toEqual(["baz"]);
  });
  it("accepts aliases:: and full-width separators while quoted values suppress refs", () => {
    expect(aliasNames("aliases:: Foo， Bar, Baz")).toEqual(["Bar", "Baz", "Foo"]);
    expect(aliasNames('alias:: "Foo, Bar"')).toEqual([]);
  });
  it("reads every alias line, and a properties-only first block only when there is no pre-block", () => {
    expect(aliasNames("alias:: A\nalias:: B")).toEqual(["A", "B"]);
    expect(page_alias_spellings(undefined, "alias:: B", false)).toEqual(["B"]);
    expect(page_alias_spellings("alias:: A", "alias:: B", false)).toEqual(["A"]);
    expect(page_alias_spellings(undefined, "alias:: B\nid:: 6539", false)).toEqual([]);
  });
});

describe("pageProperties", () => {
  it("markdown key:: value lines", () => {
    expect(pageProperties("title:: P\ntags:: a, b")).toEqual([
      ["title", "P"],
      ["tags", "a, b"],
    ]);
  });
  it("renders the page properties: the top property lines, never later or fenced lookalikes", () => {
    // The first property node before the first block (OG extract-blocks); a blank line ends it.
    // After opening text it is opening text (named difference: OG reads `custom` there).
    expect(pageProperties("Intro\ncustom:: not-a-header")).toEqual([]);
    expect(pageProperties("```\ncustom:: not-a-header\n```")).toEqual([]);
    expect(pageProperties("klíč:: hodnota\n\ncustom/key:: value\n\nIntro\nlater:: body")).toEqual([
      ["klíč", "hodnota"],
    ]);
  });
  it("org #+KEY: directives and :PROPERTIES: drawer (keys lowercased)", () => {
    expect(pageProperties("#+TITLE: org-sink\n#+FILETAGS: :demo:org:", "org")).toEqual([
      ["title", "org-sink"],
      ["filetags", ":demo:org:"],
    ]);
    expect(pageProperties(":PROPERTIES:\n:key: value\n:END:", "org")).toEqual([["key", "value"]]);
    expect(pageProperties("alias:: Ghost\n#+ALIAS: Novel", "org")).toEqual([["alias", "Novel"]]);
    expect(pageProperties(":PROPERTIES:\n:alias: Vacant\n:END:", "org")).toEqual([["alias", "Vacant"]]);
  });
});

describe("isPropertyLine", () => {
  it("accepts a key:: value line and rejects prose", () => {
    expect(isPropertyLine("alias:: foo")).toBe(true);
    expect(isPropertyLine("just some text")).toBe(false);
    expect(isPropertyLine(":: leading")).toBe(false);
  });
});

describe("visibleBody strips header chrome from the body text", () => {
  it("strips marker / priority / heading prefix from the first line", () => {
    expect(visibleBody("TODO [#A] ## ship it", "md")).toEqual(["ship it"]);
    expect(visibleBody("DOING write the doc", "md")).toEqual(["write the doc"]);
  });
  it("removes a standalone SCHEDULED/DEADLINE planning line (it's a date badge)", () => {
    expect(visibleBody("TODO ship it\nSCHEDULED: <2026-07-06 Mon>", "md")).toEqual(["ship it"]);
    expect(visibleBody("\nDEADLINE: <2026-07-06 Mon>\npay rent", "md")).toEqual(["pay rent"]);
  });
  it("shows a first line that holds only a date, which is the block's title (GH #1012)", () => {
    expect(visibleBody("DEADLINE: <2026-07-06 Mon>\npay rent", "md")).toEqual(["DEADLINE: <2026-07-06 Mon>", "pay rent"]);
  });
  it("keeps an inline (non-standalone) SCHEDULED as body text (not a real timestamp)", () => {
    // Mirrors lsdoc: only a standalone planning line is a Timestamp; inline stays text.
    expect(visibleBody("do SCHEDULED: <2026-07-06 Mon> the thing", "md")).toEqual([
      "do SCHEDULED: <2026-07-06 Mon> the thing",
    ]);
  });
});

describe("visibleBody removes exactly the metadata lsdoc accepted (I-12)", () => {
  it("drops one planning line carrying SCHEDULED and DEADLINE together", () => {
    expect(visibleBody("first\nSCHEDULED: <2026-01-01 Thu> DEADLINE: <2026-01-02 Fri>\nbody", "md")).toEqual([
      "first",
      "body",
    ]);
  });
  it("keeps the text of a drawer that never closes (it is body, not metadata)", () => {
    expect(visibleBody("first\n:LOGBOOK:\nbody after the open drawer", "md")).toEqual([
      "first",
      ":LOGBOOK:",
      "body after the open drawer",
    ]);
  });
  it("keeps a CLOCK-looking line outside any drawer", () => {
    expect(visibleBody("first\nCLOCK: not really a clock\nbody", "md")).toEqual([
      "first",
      "CLOCK: not really a clock",
      "body",
    ]);
  });
  it("still drops a closed PROPERTIES drawer and a real logbook drawer", () => {
    expect(visibleBody("first\n  :PROPERTIES:\n  :a: b\n  :END:\nbody", "md")).toEqual(["first", "body"]);
    expect(
      visibleBody("TODO first\n:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00:00]--[2026-01-01 Thu 10:05:00] =>  00:05:00\n:END:\nbody", "md"),
    ).toEqual(["first", "body"]);
  });
});

describe("isRenderHiddenProp is the Rust render_facets answer (I-12)", () => {
  it("hides the built-ins, tine.* and logseq.table.*, and shows other logseq.* keys", () => {
    for (const key of ["id", "logseq.color", "hl-color", "Created_At", "tine.view", "logseq.table.version"]) {
      expect(isRenderHiddenProp(key), key).toBe(true);
    }
    for (const key of ["logseq.custom", "status", "public", "title", "icon", "filters"]) expect(isRenderHiddenProp(key), key).toBe(false);
  });
  it("applies the graph's :block-hidden-properties after the shared key fold", () => {
    expect(isRenderHiddenProp("mine", ["Mine"])).toBe(true);
    expect(isRenderHiddenProp("other", ["Mine"])).toBe(false);
  });
});

describe("authoredPreviewExcerpt", () => {
  it("returns raw verbatim on unknown format without reading marker or parsing", () => {
    const parse = vi.spyOn(wasm, "parse_block_bundle_json");
    const body = vi.spyOn(wasm, "authored_body_json");
    const reads: Record<string, number> = {};
    const raw = "TODO [#A] **keep**\nowner:: hidden\n\nnext\r\n";
    const block = new Proxy(Object.freeze({ raw, marker: "TODO" }), {
      get(target, prop, receiver) {
        if (typeof prop === "string") reads[prop] = (reads[prop] ?? 0) + 1;
        return Reflect.get(target, prop, receiver);
      },
    });
    try {
      expect(authoredPreviewExcerpt(block, undefined)).toBe(raw);
      expect(reads).toEqual({ raw: 1 });
      expect(parse).not.toHaveBeenCalled();
      expect(body).not.toHaveBeenCalled();
    } finally {
      parse.mockRestore();
      body.mockRestore();
    }
  });

  it("reads raw and marker once each on known format and joins truthy marker with body", () => {
    const reads: Record<string, number> = {};
    const block = new Proxy(Object.freeze({ raw: "TODO [#A] **Ship** [[Release]]\nowner:: team\nnext", marker: "TODO" }), {
      get(target, prop, receiver) {
        if (typeof prop === "string") reads[prop] = (reads[prop] ?? 0) + 1;
        return Reflect.get(target, prop, receiver);
      },
    });
    expect(authoredPreviewExcerpt(block, "md")).toBe("TODO **Ship** [[Release]] next");
    expect(reads).toEqual({ marker: 1, raw: 1 });
  });

  it.each<[string, { raw: string; marker?: string }, Format, string]>([
    ["marker with empty body returns marker alone", { raw: "TODO ", marker: "TODO" }, "md", "TODO"],
    ["marker with property-only body returns marker alone", { raw: "status:: open", marker: "DOING" }, "md", "DOING"],
    ["truthy whitespace marker counts without trimming", { raw: "hello", marker: " " }, "md", "  hello"],
    ["truthy whitespace marker with empty body stays verbatim", { raw: "status:: open", marker: " " }, "md", " "],
    ["empty marker returns body without leading space", { raw: "TODO [#A] work", marker: "" }, "md", "work"],
    ["absent marker does not reparse marker into output", { raw: "TODO [#A] work" }, "md", "work"],
    ["empty body without marker stays empty without blank fallback", { raw: "status:: open" }, "md", ""],
    ["preserves internal spaces, Unicode, BOM and continuation", { raw: "\uFEFFa   b 😀\n\nمرحبا" }, "md", "\uFEFFa   b 😀  مرحبا"],
    ["strips Org drawer and planning while keeping marker", { raw: "DONE [#B] write\n:PROPERTIES:\n:ID: x\n:END:\nSCHEDULED: <2026-01-01 Thu>\nmore", marker: "DONE" }, "org", "DONE write more"],
    ["strips heading prefix and properties when marker is absent", { raw: "## Heading\nkey:: val\n[link](https://example.org)" }, "md", "Heading [link](https://example.org)"],
  ])("%s", (_label, block, format, expected) => {
    const frozen = Object.freeze(block);
    expect(authoredPreviewExcerpt(frozen, format)).toBe(expected);
    if (!block.marker) expect(authoredPreviewExcerpt(frozen, format)).toBe(authoredBlockExcerpt(block.raw, format));
  });
});

// Each question about a macro, a code fence, a heading and a property key has
// one answerer: the parser. These tests state what the user gets.
import { beforeAll, describe, expect, it } from "vitest";
import { block_reference_names } from "../interface/wasm/lsdoc_wasm.js";
import { initParser, parseBlock } from "./parse";
import { detectMacro } from "../render/Rendered";
import { referenceCompletion } from "../editor/referenceCompletion";
import { caretInFence } from "./fences";
import { facetsOf, isAnnotationProperties } from "./facets";
import { exportSourceRaw } from "../render/export/exportProjection";
import { annotationInfo } from "../document/annotation";
import { blockHasFoldableBody, blockHasPageEmbed } from "../document";
import { setDoc } from "../document/model";
import { authoredBlockExcerpt, authoredBlockLine, crumbLineLabel, visibleBody } from "../render/block";
import { splitProps, HIDE_ALL } from ".";

beforeAll(() => initParser());

const UUID = "6512c2f0-0000-4000-8000-000000000001";

const withBlock = (raw: string) => {
  setDoc("byId", "parser-says-it", { id: "parser-says-it", raw, collapsed: false, parent: null, page: "probe", children: [] } as never);
  return "parser-says-it";
};

describe("a macro is an embed everywhere exactly when its name is embed", () => {
  it.each([["embed", true], ["Embed", false], ["EMBED", false], ["embed-x", false]])("{{%s ...}}", (name, isEmbed) => {
    for (const target of [`((${UUID}))`, "[[Page]]"]) {
      expect(detectMacro(`{{${name} ${target}}}`, "md")?.kind === "embed").toBe(isEmbed);
    }
    const raw = `{{${name} [[fo]]}}`, caret = raw.indexOf("fo") + 2;
    expect(referenceCompletion(raw, raw.slice(0, caret), 0, caret, "md")?.kind === "page").toBe(isEmbed);
    // What the linked references of the embedded page are made of.
    expect(block_reference_names(`{{${name} [[Page]]}}`, false).includes("Page")).toBe(isEmbed);
    const id = withBlock(`{{${name} [[Page]]}}`);
    expect(blockHasPageEmbed(id)).toBe(isEmbed);
    expect(blockHasFoldableBody(id)).toBe(isEmbed);
  });

  it("the form without a space still has the exact name", () => {
    expect(detectMacro(`{{embed((${UUID}))}}`, "md")?.kind).toBe("embed");
  });

  it("an embed with nothing to show has no fold arrow", () => {
    expect(blockHasFoldableBody(withBlock("{{embed [[]]}}"))).toBe(false);
  });
});

describe("a code fence is where the parser says", () => {
  const long = "intro\n````\ncode\n```\n`a:: b` tail";
  it("a longer opener closed by three backticks hides nothing after it", () => {
    expect(splitProps(long, HIDE_ALL, "md")).toMatchObject({ hidden: "" });
    expect(facetsOf(long, "md").properties).toEqual([]);
  });
  it("a fenced line that looks like a property is still code, and so is one outside it", () => {
    const raw = "```\n`a:: b` x\n```\n`c:: d` tail";
    expect(facetsOf(raw, "md").properties).toEqual([]);
    expect(JSON.stringify(parseBlock(raw, false))).toContain("c:: d");
    expect(JSON.stringify(parseBlock(raw, false))).toContain("a:: b` x");
  });
  it.each(["\u3000", "\u00a0"])("a wide or no-break space before backticks opens no fence (%j)", space => {
    for (const tail of ["", `\n${space}\`\`\`\nafter`]) {
      const raw = `${space}\`\`\`js\nlet x${tail}`;
      expect(JSON.stringify(parseBlock(raw, false))).not.toMatch(/"kind":"(src|code|example)/);
      expect(caretInFence(raw, raw.length)).toBe(false);
    }
  });
  it("an unclosed fence is still code to the editor", () => {
    expect(caretInFence("\t```js\nlet x", 11)).toBe(true);
    expect(facetsOf("```\n`a:: b` tail", "md").properties).toEqual([]);
  });
});

/** No line that begins with a backtick is hidden, a property, or missing from
 *  an export without properties. */
function backtickLinesStay(raw: string) {
  const shown = visibleBody(raw, "md").join("\n");
  const exported = exportSourceRaw({ raw, format: "md", children: [] } as never, true);
  for (const line of raw.split("\n").filter(line => line.startsWith("`"))) {
    expect(shown, JSON.stringify(raw)).toContain(line);
    expect(exported, JSON.stringify(raw)).toContain(line);
  }
  expect(facetsOf(raw, "md").properties.filter(([key]) => key.startsWith("`")), JSON.stringify(raw)).toEqual([]);
}

describe("a line that begins with a backtick is never a property", () => {
  it.each([
    "```sh\n`x:: 1\n```\n`a:: b` tail",
    "intro\n```\n`example:: unfinished\n```\n`a:: b` tail",
    "intro\n```\nx\n```\n`unfinished\n```text\nexample:: one\nend`\nprivate:: example\n```",
    "```\ncode\n```\nintro\n`a:: b\n```inside continued` tail",
    "intro\n````\ncode\n```\n`a:: b` tail",
    "\u3000```js\n`a:: b` tail\n\u3000```",
  ])("%j", raw => backtickLinesStay(raw));

  it("over text made of fences, backticks and keys", () => {
    const parts = ["```", "````", "```text", "~~~", "\u3000```", "`a:: b` tail", "`x:: 1", "end`", "private:: v", "text", "```i` t", "`c:: d"];
    let seed = 1;
    const next = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
    for (let round = 0; round < 1500; round++) {
      backtickLinesStay(Array.from({ length: 2 + next(7) }, () => parts[next(parts.length)]).join("\n"));
    }
  });

  it("a code span over a line end that holds :: is text with its backticks, like any other such span", () => {
    const raw = "`a:: b\nc` tail";
    expect(visibleBody(raw, "md")).toEqual(["`a:: b", "c` tail"]);
    expect(JSON.stringify(parseBlock(raw, false))).not.toContain('"k":"code"');
  });
});

describe("every line loses the hashes its block shows as a heading, and no other", () => {
  const before = [[], ["id:: 6512c2f0-0000-4000-8000-000000000001"], ["status:: open"], ["SCHEDULED: <2026-01-01 Thu>"],
    [":LOGBOOK:", ":END:"], [""], ["", ""], ["TODO"], ["DONE done"], ["plain words"], ["# First"]];
  const titles = [["## Title"], ["## Title", "### Second"], ["#\tTitle"], ["  ## Title"], ["## TODO Title"]];
  const headings = (blocks: ReturnType<typeof parseBlock>) => blocks.flatMap(b =>
    (b.kind === "heading" || b.kind === "bullet") && b.size != null
      ? [b.inline.map(i => "text" in i ? i.text : "").join("")] : []);

  it.each(["md", "org"] as const)("%s", format => {
    for (const head of before) for (const title of titles) {
      const raw = [...head, ...title].join("\n"), note = JSON.stringify(raw);
      const shown = headings(parseBlock(raw, format === "org"));
      if (format === "md") expect(shown.length, note).toBeGreaterThan(0);
      else expect(shown, note).toEqual([]);
      // The reference and its preview draw these lines; the board card the first; the table cell all of them.
      const lines = visibleBody(raw, format);
      for (const text of shown) {
        expect(lines.map(line => line.trim()), note).toContain(text.trim());
      }
      if (format === "md") expect(lines.filter(line => /^\s*#+\s/.test(line)), note).toEqual([]);
      else expect(lines.filter(line => line.includes("Title")), note).toEqual(title.filter(line => line.includes("Title")));
      expect(crumbLineLabel(raw, format), note).toBe(lines[0]);
      expect(authoredBlockLine(raw, format), note).toBe(lines[0]);
      expect(authoredBlockExcerpt(raw, format), note).toBe(lines.join(" "));
    }
  });
});

describe("a PDF mark's keys by any spelling", () => {
  it("HL-Page and hl_color are the same keys", () => {
    expect(annotationInfo([["ls-type", "annotation"], ["HL-Page", "3"], ["hl_color", "red"]])).toMatchObject({ hlPage: 3, color: "red" });
    expect(isAnnotationProperties([["Ls_Type", "annotation"]])).toBe(true);
    expect(annotationInfo(facetsOf("words\nLs-Type:: annotation\nHL-Page:: 3", "md").properties)).toMatchObject({ hlPage: 3 });
  });
});

describe("hashes go exactly where the parser found a heading", () => {
  it.each([
    ["TODO ## foo", "## foo"],
    ["TODO # 5 apples", "# 5 apples"],
    ["## foo", "foo"],
    ["## TODO foo", "foo"],
    ["## TODO # x", "# x"],
    ["## [#A] foo", "foo"],
    ["#\tTitle", "Title"],
    ["  ## y", "y"],
    ["## #tag", "#tag"],
    ["####### x", "x"],
    ["#tag text", "#tag text"],
  ])("%j shows %j", (raw, want) => {
    expect(crumbLineLabel(raw, "md").trimStart()).toBe(want);
    expect(visibleBody(raw, "md")[0].trimStart()).toBe(want);
  });
  it("a heading:: property takes no tag's hash", () => {
    expect(crumbLineLabel("#tag text\nheading:: 2", "md")).toBe("#tag text");
  });
  it("an Org line that starts with a hash keeps it", () => {
    expect(crumbLineLabel("# x", "org")).toBe("# x");
  });
});

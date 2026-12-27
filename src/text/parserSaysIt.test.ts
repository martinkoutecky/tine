// Each question about a macro, a code fence and a property key has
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
import { visibleBody } from "../render/block";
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

describe("a PDF mark's keys by any spelling", () => {
  it("HL-Page and hl_color are the same keys", () => {
    expect(annotationInfo([["ls-type", "annotation"], ["HL-Page", "3"], ["hl_color", "red"]])).toMatchObject({ hlPage: 3, color: "red" });
    expect(isAnnotationProperties([["Ls_Type", "annotation"]])).toBe(true);
    expect(annotationInfo(facetsOf("words\nLs-Type:: annotation\nHL-Page:: 3", "md").properties)).toMatchObject({ hlPage: 3 });
  });
});

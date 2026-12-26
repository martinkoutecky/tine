// Each question about a macro, a code fence, a heading and a property key has
// one answerer: the parser. These tests state what the user gets.
import { beforeAll, describe, expect, it } from "vitest";
import { block_reference_names } from "../interface/wasm/lsdoc_wasm.js";
import { initParser, parseBlock } from "./parse";
import { detectMacro } from "../render/Rendered";
import { referenceCompletion } from "../editor/referenceCompletion";
import { caretInFence } from "./fences";
import { facetsOf, isAnnotationProperties } from "./facets";
import { annotationInfo } from "../document/annotation";
import { blockHasFoldableBody, blockHasPageEmbed } from "../document";
import { setDoc } from "../document/model";
import { crumbLineLabel, visibleBody } from "../render/block";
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
  it("a fenced line that looks like a property is still code, and one outside it is shielded", () => {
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
    ["####### x", "####### x"],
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

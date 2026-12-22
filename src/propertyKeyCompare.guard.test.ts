import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { beforeAll, expect, it } from "vitest";
import { pdfFileForPage } from "./document/annotation";
import { pageRowFieldValue } from "./query/queryView";
import { queryScopedDisplayPropertyPatch } from "./query/queryViewProperties";
import { propertyValueFace } from "./render/block";
import { formulasOf } from "./sheet/formulaFields";
import { initParser } from "./text/parse";
import { sheetConfig } from "./text/sheetConfig";

beforeAll(initParser);

/** Files that lower-case a property name for another question. */
const OTHER_QUESTIONS: Record<string, string> = {
  "src/document/model.ts": "a block id's letters, in the index of loaded id holders",
  "src/query/QueryBuilderView.tsx": "the picker's search text inside a name",
  "src/query/queryResultIdentity.ts": "a changed spelling is a changed row",
  "src/render/renderedText.ts": "whether two parsed rows are the same line",
};
/** A name read from a property row: `[key` of a pair, or `.key` of a parsed row (`e.key` is the keyboard's). */
const PAIR = /\(?\[(\w+)(?:, \w+)?\](?:\) =>| of )/g;
const NAME = String.raw`(?:(?<!\b(?:e|event))\??\.key|(?<![.\w])(?:key|rawKey|propertyKey)`;

function comparesOwnFold(source: string): boolean {
  const names = new Set([...source.matchAll(PAIR)].map((match) => match[1]));
  const pairs = [...names].map((name) => String.raw`|(?<![.\w])${name}`).join("");
  return new RegExp(`${NAME}${pairs})(?:\\.trim\\(\\))?\\.toLowerCase\\(\\)`).test(source);
}

function* production(root: string): Generator<string> {
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const path = join(root, entry.name);
    if (entry.isDirectory()) yield* production(path);
    else if (/\.tsx?$/.test(path) && !/\.test\.|\.gen\.ts$|_bytes\.ts$/.test(path)) yield path;
  }
}

// Which property a written key means is one question: imitate `propertyKeyNorm`, `readPropertyValue` or `propertiesByIdentity`.
it("compares a property name only by its owner's fold", () => {
  expect(comparesOwnFold('p.find(([key]) => key.toLowerCase() === "file-path")')).toBe(true);
  expect(comparesOwnFold('p.find(([n, v]) => n.trim().toLowerCase() === x)')).toBe(true);
  expect(comparesOwnFold('rows.some((row) => row.key.toLowerCase() === "title")')).toBe(true);
  expect(comparesOwnFold('if (e.key.toLowerCase() === "v") x(([key, value]) => value.toLowerCase())')).toBe(false);
  const found = [...production("src")].filter((path) => comparesOwnFold(readFileSync(path, "utf8")));
  expect(found.sort()).toEqual(Object.keys(OTHER_QUESTIONS));
});

it("finds a field under every spelling of its name", () => {
  expect(pdfFileForPage({ pre_block: "file_path:: ../assets/a.pdf", format: "md" })).toBe("a.pdf");
  expect(pageRowFieldValue({ name: "P", kind: "page" }, { properties: [["due_date", "x"]] } as never, "prop:Due Date")).toBe("x");
  expect(sheetConfig([["tine.group_by", "status"]]).groupBy).toBe("status");
  expect([...formulasOf([["Tine.Formula.total", "1"]]).keys()]).toEqual(["total"]);
  expect(queryScopedDisplayPropertyPatch({ scope: "page", properties: [["tine.page-group_field", "a"]] }))
    .toEqual([["tine.page-group-field", null]]);
  expect(propertyValueFace(" Icon", "x", "md", [])).toBe("icon");
});

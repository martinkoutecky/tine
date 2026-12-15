import { readFileSync, readdirSync } from "node:fs";
import { expect, it } from "vitest";
import type { RowPosition } from "./embedRowHost";

const owner = "render/block/embedRowHost.ts";
const files = readdirSync("src", { recursive: true, encoding: "utf8" })
  .map(path => path.replaceAll("\\", "/"))
  .filter(path => /\.tsx?$/.test(path) && !/(\.test\.|\.spec\.|^tests\/)/.test(path))
  .map(path => ({ path, source: readFileSync("src/" + path, "utf8") }));
const implementation = files.find(file => file.path === owner)!.source;

function sites(pattern: RegExp) {
  return files.flatMap(({ path, source }) => Array.from(source.matchAll(pattern), match => {
    const before = source.slice(0, match.index);
    const line = before.split("\n").length;
    return { path, match, line, before };
  }));
}

it("G1 resolves a host or the row's own position in one place", () => {
  const fallbacks = sites(/\browHost(?:\?\.)?\([^)]*\)(?:\?\.\w+)?\s*(?:\?\?\s*(?!\s*null\b)|\?\s*rowHost\()/g);
  const locations = fallbacks.filter(hit => hit.path !== owner).map(({ path, line, before }) => {
    const swipe = before.lastIndexOf("followBlockSwipe(");
    return path + ":" + (swipe > before.lastIndexOf(";\n") && swipe >= 0 ? before.slice(0, swipe).split("\n").length : line);
  });
  expect([...new Set(locations)]).toEqual([]);
});

it("G2 installs the triple only through selectAtPosition, apart from the two gesture starts", () => {
  const calls = sites(/\b(\w+)\s*\(\s*(\w+)\.id\s*,\s*\2\.scope(?:\s*\?\?\s*null)?\s*,\s*\2\.surface\s*\)/g);
  const exceptions: string[] = [], violations: string[] = [];
  let installs = 0;
  for (const { path, match, line, before } of calls) {
    const [, callee, name] = match;
    if (path === owner && /function selectAtPosition\([^{}]*\{\s*$/.test(before)) installs++;
    else if (path === "render/blockGestures.ts" && callee === "selectBlock") exceptions.push(name);
    else violations.push(path + ":" + line + " " + callee);
  }
  expect({ violations, exceptions, installs }).toEqual({ violations: [], exceptions: ["from", "anchor"], installs: 1 });
});

it("G3 keeps construction private to the position factory", () => {
  expect(implementation).toMatch(/class RowPosition\s*\{[^}]*private constructor/);
  expect(sites(/\bnew\s+RowPosition\b/g).map(hit => hit.path)).toEqual([owner]);
});

function spread(p: RowPosition): RowPosition {
  // @ts-expect-error Spreading the fields must lose the private identity.
  return { ...p };
}
void spread;

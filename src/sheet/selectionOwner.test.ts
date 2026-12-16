import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("keeps block exits inside private exitSheet and reveals on the view adapter", () => {
  const sources = readdirSync("src/sheet", { recursive: true, encoding: "utf8" })
    .filter(path => /\.tsx?$/.test(path) && !path.endsWith(".test.ts") && !path.endsWith(".test.tsx"))
    .map(path => [path, readFileSync("src/sheet/" + path, "utf8")] as const);
  const sheet = sources.map(([, source]) => source).join("\n");
  const selection = sources.find(([path]) => path === "selection.ts")![1];
  const exit = selection.match(/^function exitSheet\([\s\S]*?^}/m)?.[0] ?? "";
  expect.soft(sheet.match(/\bselectBlock\s*\(/g)).toHaveLength(1);
  expect.soft(exit).toMatch(/\bselectBlock\s*\(/);
  expect.soft(selection.match(/export\s*{[^}]*\bexitSheet\b/g)).toBeNull();
  expect.soft(sheet.match(/\b(registerSheetVisibilityHook|visibilityHooks)\b/g)).toBeNull();
});

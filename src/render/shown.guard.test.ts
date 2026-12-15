import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("keeps the logical Text, break and image walk in shown.ts", () => {
  const others = readdirSync("src", { recursive: true, encoding: "utf8" }).filter(path => {
    if (!/\.tsx?$/.test(path) || /\.test\.|_bytes\.ts$/.test(path)) return false;
    if (path.replaceAll("\\", "/") === "render/shown.ts") return false;
    const source = readFileSync(`src/${path}`, "utf8");
    return /\b(?:childNodes|firstChild|createTreeWalker)\b/.test(source)
      && /\b(?:TEXT_NODE|textContent|nodeValue)\b/.test(source)
      && /(?:===?|case)\s*["']br["']/i.test(source) && /["']img["']/i.test(source)
      && /["']alt["']|\.alt\b/.test(source);
  });
  expect(others).toEqual([]);
});
